# Especificación técnica — nat-relay

## 1. Propósito y alcance

`nat-relay` es un servidor de reenvío (relay) TCP que permite a dos procesos
ubicados detrás de NATs distintos (y por tanto sin IP pública ni forma de
aceptar conexiones entrantes directas) intercambiar datos como si estuvieran
conectados punto a punto.

**Está dentro del alcance:**
- Emparejamiento de exactamente dos conexiones TCP por sesión.
- Reenvío bidireccional de bytes sin interpretar el contenido (proxy
  transparente, sin framing propio).
- Autenticación simple mediante token compartido.
- Timeouts configurables para el handshake y la espera de pareja.

**Fuera de alcance (explícitamente):**
- Cifrado del tráfico entre peers y relay.
- NAT traversal por hole-punching (UDP). Esta solución evita el problema
  de NAT por la vía de un intermediario con IP pública, no perforando el NAT.
- Descubrimiento de sesiones o señalización (el `session_id` se acuerda
  fuera de banda, por la aplicación cliente).
- Persistencia de sesiones entre reinicios del proceso.
- Más de dos peers por sesión.

## 2. Modelo del sistema

```
 Peer A                    nat-relay (IP pública)                  Peer B
(detrás de NAT-A)                                              (detrás de NAT-B)
     │                                                                 │
     │──── TCP saliente ────────────►│                                │
     │      HELLO <id> <token>       │                                │
     │                                │◄──── TCP saliente ─────────────│
     │                                │       HELLO <id> <token>       │
     │◄─────────── OK ───────────────│─────────────── OK ────────────►│
     │                                │                                │
     │══════════ bytes A→B reenviados a través del relay ════════════►│
     │◄═════════ bytes B→A reenviados a través del relay ═════════════│
```

Ambos peers son siempre los que **inician** la conexión hacia el relay
(salida, no entrada), que es justamente lo que un NAT normalmente permite
sin configuración adicional. El relay es el único componente que necesita
ser alcanzable públicamente.

## 3. Componentes internos

| Componente | Responsabilidad |
|---|---|
| `main` (loop de `accept`) | Acepta conexiones TCP entrantes y lanza una tarea async (`tokio::spawn`) por cada una. |
| `handle_client` | Lee y valida el `HELLO`, aplica autenticación, gestiona el emparejamiento. |
| `WaitMap` (`Arc<Mutex<HashMap<String, oneshot::Sender<TcpStream>>>>`) | Registro de sesiones esperando pareja. Clave: `session_id`. Valor: canal para entregarle el socket del segundo peer a la tarea del primero. |
| `relay` | Una vez emparejados ambos sockets, ejecuta `tokio::io::copy_bidirectional` hasta que uno de los dos lados cierre. |

### 3.1 Modelo de concurrencia

- Una tarea async de Tokio por conexión aceptada (modelo *task-per-connection*, no *thread-per-connection*): escala a miles de conexiones concurrentes con bajo overhead.
- El `WaitMap` es el único estado compartido entre tareas; se protege con un `tokio::sync::Mutex` y se mantiene el lock solo durante operaciones puntuales (`insert`/`remove`), nunca durante I/O de red — evita contención prolongada.
- El emparejamiento usa un `oneshot::channel`: la tarea del primer peer en llegar se bloquea esperando en el receptor (`rx.await` con `timeout`); la tarea del segundo peer, al encontrar la entrada, le entrega su `TcpStream` por el canal y termina — la tarea que sigue viva y hace el `relay()` es siempre la del primer peer.
- No hay estado compartido durante el reenvío de bytes: cada sesión emparejada vive de forma aislada en su propia tarea con dos sockets propios.

## 4. Especificación del protocolo de aplicación

### 4.1 Mensaje de saludo (única vez, por conexión)

```
HELLO <session_id> [<token>]\n
```

- Codificación: UTF-8, terminado en `\n` (se lee con `read_line`, tolera `\r\n`).
- `session_id`: token opaco elegido por el cliente; sin espacios (se parte por whitespace). Debe coincidir exactamente entre ambos peers de una sesión.
- `token`: opcional. Obligatorio solo si el servidor se levantó con `--token`; si no coincide exactamente, el servidor responde `ERROR AUTH\n` y cierra.

### 4.2 Respuestas del servidor

| Mensaje | Significado | Conexión |
|---|---|---|
| `OK\n` | Emparejamiento exitoso; a partir de aquí el socket entra en modo reenvío puro | permanece abierta |
| `ERROR AUTH\n` | Token ausente o incorrecto | se cierra |
| `ERROR TIMEOUT\n` | Nadie llegó con el mismo `session_id` dentro de `--pair-timeout-secs` | se cierra |
| *(sin respuesta, cierre directo)* | `HELLO` malformado, línea vacía, o no llegó ningún byte dentro de `--hello-timeout-secs` | se cierra |

### 4.3 Fase de reenvío

Tras el `OK\n`, el servidor no vuelve a interpretar el tráfico: es un pipe
bidireccional binario transparente (`tokio::io::copy_bidirectional`). No
hay framing, no hay keep-alive propio del protocolo, no hay mensajes de
control adicionales. El cierre de cualquiera de los dos sockets (FIN o
error) termina la sesión completa; el otro lado ve su lectura devolver EOF.

## 5. Máquina de estados por conexión

```
        HELLO recibido y válido
CONNECTED ───────────────────► WAITING_FOR_PEER ──── llega el par ────► PAIRED ──── FIN/error ────► CLOSED
    │            │                     │
    │            │              timeout / error
    │       HELLO inválido /          │
    │       auth fallida / timeout    ▼
    │            │                 CLOSED
    ▼            ▼
 CLOSED       CLOSED
```

`PAIRED` es el único estado en el que hay reenvío de datos de aplicación;
en todos los demás solo se procesa el protocolo de handshake.

## 6. Parámetros de configuración

| Parámetro CLI | Tipo | Default | Efecto |
|---|---|---|---|
| `--listen` | `SocketAddr` | `0.0.0.0:9000` | Dirección/puerto de escucha |
| `--token` | `Option<String>` | ninguno | Si está presente, exige autenticación en cada `HELLO` |
| `--pair-timeout-secs` | `u64` | `30` | Ventana máxima para que llegue el segundo peer |
| `--hello-timeout-secs` | `u64` | `10` | Ventana máxima para recibir la línea `HELLO` tras conectar |

No hay archivo de configuración; todo se pasa por flags o se fija en el
`ExecStart` del servicio (systemd, docker, etc.).

## 7. Manejo de errores y casos límite

- **Socket cerrado mientras espera pareja**: el `oneshot::Sender` se dropea; la tarea que envía detecta el error al hacer `.send()` y termina limpiamente sin pánico.
- **Dos `HELLO` con el mismo `session_id` llegando casi simultáneamente**: el lock del `WaitMap` serializa el `remove`/`insert`, por lo que solo uno de los dos puede ser "el primero"; no hay condición de carrera que deje sesiones huérfanas.
- **`session_id` reutilizado tras cerrarse una sesión anterior**: no hay problema — la entrada en `WaitMap` se elimina al emparejar o al expirar por timeout, así que un `session_id` viejo puede reutilizarse libremente.
- **Timeout de espera de pareja**: se limpia explícitamente la entrada del `WaitMap` antes de cerrar, evitando fugas de memoria por sesiones nunca completadas.
- **Fallos de `accept()`** (p. ej. descriptores de archivo agotados): se loguean y el loop principal continúa aceptando; no tumba el proceso.

## 8. Requisitos no funcionales

| Aspecto | Estado actual |
|---|---|
| **Escalabilidad** | Miles de sesiones concurrentes (limitado por RAM/FDs del SO, no por el diseño) |
| **Disponibilidad** | Sin estado persistente ni clustering; un solo proceso, sin failover |
| **Confidencialidad** | Ninguna — tráfico en texto plano/binario sin cifrar |
| **Integridad** | Ninguna garantía adicional a la que da TCP |
| **Autenticación** | Token compartido único y estático, opcional |
| **Autorización** | Binaria (tiene el token correcto o no); no hay control por sesión/usuario |
| **Observabilidad** | Logging estructurado por línea vía `log`/`env_logger`; sin métricas expuestas |
| **Rate limiting** | No implementado |

## 9. Superficie de amenazas conocida (ver también README §Seguridad)

- Sin cifrado → cualquiera en la ruta de red puede leer/modificar el tráfico. Mitigación recomendada: cifrado de aplicación (TLS o Noise) por encima de este transporte.
- Token único global → si se filtra, cualquiera puede crear/secuestrar sesiones. Mitigación: rotación periódica, o extender a tokens por par de peers.
- Sin rate limiting → expuesto a agotamiento de conexiones/FDs por un cliente abusivo. Mitigación: proxy delante con límites, o extensión del código con un limitador por IP.
- `session_id` adivinable → un tercero que adivine el id de una sesión activa puede intentar colarse como "segundo peer" antes que el legítimo. Mitigación: usar IDs de sesión de alta entropía (UUID v4 o similar), nunca secuenciales.

## 10. Extensiones futuras (no implementadas)

- TLS terminado en el propio relay (`rustls`) para cifrar el tramo peer↔relay.
- Métricas Prometheus (`/metrics`) con sesiones activas, bytes totales, conexiones rechazadas.
- Límite de sesiones concurrentes por token.
- Variante UDP para casos de baja latencia (requeriría rediseño tipo TURN real, fuera del alcance de este documento).
