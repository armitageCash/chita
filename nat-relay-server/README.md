# nat-relay

Relay TCP genérico en Rust (async, con `tokio`) para conectar dos peers que
están cada uno detrás de su propio NAT y no pueden alcanzarse directamente.

Ambos peers abren una conexión saliente hacia el relay (que sí tiene IP
pública), se "presentan" con un identificador de sesión compartido, y el
relay los empareja y empieza a copiar bytes en ambas direcciones como si
estuvieran conectados directamente. Es la misma idea de fondo que un
servidor TURN, pero simplificado a TCP puro y sin las partes específicas de
WebRTC.

## Cuándo usar esto (y cuándo no)

- **Sí te sirve** si controlas ambos extremos de la conexión (tu propia app
  cliente-servidor, dos instancias de tu programa, etc.) y solo necesitas
  un punto de encuentro con IP pública para saltarte el NAT.
- **No es** un STUN/TURN completo para WebRTC, ni un relay UDP para juegos
  en tiempo real (ahí conviene UDP + hole punching en vez de un relay TCP
  centralizado, por la latencia).

## Protocolo

1. Peer A conecta al relay y envía: `HELLO <session_id>\n`
   (o `HELLO <session_id> <token>\n` si el servidor exige autenticación)
2. Peer B hace lo mismo con el **mismo** `session_id`.
3. El relay responde `OK\n` a ambos en cuanto están emparejados, o
   `ERROR AUTH\n` / `ERROR TIMEOUT\n` si algo falla.
4. A partir de ahí, todo lo que Peer A escriba lo recibe Peer B tal cual, y
   viceversa. El relay no interpreta el contenido: es un proxy transparente.

El `session_id` lo decides tú (por ejemplo un UUID generado por un servidor
de señalización propio, o acordado por fuera de banda). Debe ser único por
pareja de conexión activa.

## Compilar

```bash
cargo build --release
```

El binario queda en `target/release/nat-relay`.

## Uso

```bash
# En el servidor con IP pública:
./nat-relay --listen 0.0.0.0:9000 --token "un-secreto-largo-y-random"

# Peer A (detrás de NAT), ejemplo con netcat:
nc relay.example.com 9000
HELLO sesion-abc un-secreto-largo-y-random

# Peer B (detrás de otro NAT):
nc relay.example.com 9000
HELLO sesion-abc un-secreto-largo-y-random
```

Desde ahí, lo que escriba uno lo recibe el otro.

### Opciones de línea de comandos

| Flag                    | Default        | Descripción                                              |
|--------------------------|----------------|-----------------------------------------------------------|
| `--listen`               | `0.0.0.0:9000` | Dirección/puerto donde escucha el relay                  |
| `--token`                | (ninguno)      | Token compartido; si se define, es obligatorio para conectar |
| `--pair-timeout-secs`    | `30`           | Cuánto espera el primer peer a que llegue el segundo      |
| `--hello-timeout-secs`   | `10`           | Cuánto espera el servidor la línea HELLO inicial          |

## Seguridad — léelo antes de exponerlo a internet

- **Usa siempre `--token`** en producción. Sin él, cualquiera que sepa (o
  adivine) un `session_id` puede secuestrar esa sesión o inyectarse en
  medio de una conexión ajena.
- El tráfico entre los peers y el relay **no va cifrado** por defecto (es
  TCP plano). Si el contenido es sensible, cifra el payload en la propia
  aplicación (p. ej. con Noise, TLS punto a punto, etc.) — el relay no lo
  hace por ti.
- El relay no limita cuántas sesiones concurrentes ni el ancho de banda
  por sesión; en un despliegue público real conviene añadir rate limiting
  y límites de conexiones simultáneas por IP (por ejemplo con un
  reverse proxy delante, o extendiendo el código).
- No hay persistencia: si el proceso se reinicia, todas las sesiones
  activas se pierden y los peers deben reconectar.

## Ideas para extenderlo

- Cifrado transporte-a-transporte usando `rustls` entre el peer y el relay.
- Métrica de bytes/sesiones activas expuesta vía HTTP (`/metrics`).
- Límite de sesiones concurrentes por token.
- Soporte UDP para casos de baja latencia (requiere un diseño distinto,
  tipo TURN real).

## Systemd (opcional)

```ini
[Unit]
Description=nat-relay
After=network.target

[Service]
ExecStart=/opt/nat-relay/nat-relay --listen 0.0.0.0:9000 --token %E_NAT_RELAY_TOKEN%
Restart=on-failure
User=nat-relay
NoNewPrivileges=true
ProtectSystem=strict

[Install]
WantedBy=multi-user.target
```

(ajusta el manejo del token a tu gestor de secretos preferido; el ejemplo
de arriba es solo ilustrativo).
