//! nat-relay: relay TCP genérico para conectar dos peers detrás de NAT.
//!
//! Protocolo:
//!   1. Ambos peers se conectan al relay (que debe tener IP pública).
//!   2. Cada uno envía una línea de texto:  HELLO <session_id> [<token>]\n
//!   3. El servidor empareja a los dos peers que usan el mismo <session_id>.
//!   4. Responde "OK\n" a ambos y a partir de ahí copia bytes en ambas
//!      direcciones (proxy transparente) hasta que alguno cierre la conexión.
//!
//! El <session_id> lo deciden los propios peers de antemano (por ejemplo,
//! un UUID generado por tu app / servidor de señalización) y actúa como
//! "sala" de emparejamiento. El <token> opcional sirve para autenticación
//! simple compartida.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use clap::Parser;
use log::{error, info, warn};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{oneshot, Mutex};
use tokio::time::timeout;

#[derive(Parser, Debug)]
#[command(name = "nat-relay", about = "Relay TCP genérico para NAT traversal")]
struct Args {
    /// Dirección y puerto donde escuchar
    #[arg(long, default_value = "0.0.0.0:9000")]
    listen: SocketAddr,

    /// Token compartido opcional que deben enviar los clientes para autenticarse
    #[arg(long)]
    token: Option<String>,

    /// Segundos que un peer espera a que llegue su pareja antes de abortar
    #[arg(long, default_value_t = 30)]
    pair_timeout_secs: u64,

    /// Segundos de espera máxima para recibir la línea HELLO inicial
    #[arg(long, default_value_t = 10)]
    hello_timeout_secs: u64,
}

/// Registro de peers esperando pareja: session_id -> canal para entregarle el socket del segundo peer
type WaitMap = Arc<Mutex<HashMap<String, oneshot::Sender<TcpStream>>>>;

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let args = Args::parse();
    let waiters: WaitMap = Arc::new(Mutex::new(HashMap::new()));

    let listener = TcpListener::bind(args.listen)
        .await
        .with_context(|| format!("no se pudo hacer bind en {}", args.listen))?;
    info!("nat-relay escuchando en {}", args.listen);
    if args.token.is_some() {
        info!("autenticación por token: activada");
    } else {
        warn!("autenticación por token: DESACTIVADA (cualquiera puede usar el relay)");
    }

    loop {
        let (socket, peer_addr) = match listener.accept().await {
            Ok(pair) => pair,
            Err(e) => {
                error!("error aceptando conexión: {e}");
                continue;
            }
        };
        let waiters = waiters.clone();
        let token = args.token.clone();
        let pair_timeout = Duration::from_secs(args.pair_timeout_secs);
        let hello_timeout = Duration::from_secs(args.hello_timeout_secs);

        tokio::spawn(async move {
            if let Err(e) = handle_client(socket, peer_addr, waiters, token, pair_timeout, hello_timeout).await {
                warn!("[{peer_addr}] sesión terminada: {e}");
            }
        });
    }
}

/// Parseo de la línea HELLO: "HELLO <session_id>" o "HELLO <session_id> <token>"
fn parse_hello(line: &str) -> Result<(String, Option<String>)> {
    let mut parts = line.trim().split_whitespace();
    let cmd = parts.next().ok_or_else(|| anyhow!("línea vacía"))?;
    if cmd != "HELLO" {
        return Err(anyhow!("comando inesperado '{cmd}', se esperaba HELLO"));
    }
    let session_id = parts
        .next()
        .ok_or_else(|| anyhow!("falta session_id"))?
        .to_string();
    let token = parts.next().map(|s| s.to_string());
    Ok((session_id, token))
}

async fn handle_client(
    socket: TcpStream,
    peer_addr: SocketAddr,
    waiters: WaitMap,
    required_token: Option<String>,
    pair_timeout: Duration,
    hello_timeout: Duration,
) -> Result<()> {
    socket.set_nodelay(true).ok();

    // Leemos la línea de saludo con timeout, usando un BufReader temporal.
    let mut reader = BufReader::new(socket);
    let mut line = String::new();
    let read_result = timeout(hello_timeout, reader.read_line(&mut line)).await;

    let n = match read_result {
        Ok(Ok(n)) => n,
        Ok(Err(e)) => return Err(anyhow!("error leyendo HELLO: {e}")),
        Err(_) => return Err(anyhow!("timeout esperando HELLO")),
    };
    if n == 0 {
        return Err(anyhow!("conexión cerrada antes de enviar HELLO"));
    }

    let (session_id, token) = parse_hello(&line)
        .with_context(|| format!("HELLO inválido: {line:?}"))?;

    if let Some(expected) = &required_token {
        if token.as_deref() != Some(expected.as_str()) {
            let mut socket = reader.into_inner();
            socket.write_all(b"ERROR AUTH\n").await.ok();
            return Err(anyhow!("token inválido"));
        }
    }

    info!("[{peer_addr}] HELLO recibido, session_id={session_id}");

    // Recuperamos el socket "puro" de vuelta (BufReader no perdió bytes: ya
    // consumimos exactamente la línea HELLO con read_line).
    let mut socket = reader.into_inner();

    // Intentamos emparejar.
    let maybe_sender = {
        let mut map = waiters.lock().await;
        map.remove(&session_id)
    };

    if let Some(sender) = maybe_sender {
        // Somos el segundo peer: confirmamos y entregamos nuestro socket
        // a la tarea del primer peer, que hará el relay.
        socket.write_all(b"OK\n").await.context("enviando OK")?;
        info!("[{peer_addr}] emparejado (segundo peer) session_id={session_id}");
        sender
            .send(socket)
            .map_err(|_| anyhow!("el primer peer se desconectó antes de emparejar"))?;
        return Ok(());
    }

    // Somos el primer peer: nos registramos y esperamos a que llegue el otro.
    let (tx, rx) = oneshot::channel::<TcpStream>();
    {
        let mut map = waiters.lock().await;
        map.insert(session_id.clone(), tx);
    }

    let peer_socket = match timeout(pair_timeout, rx).await {
        Ok(Ok(s)) => s,
        Ok(Err(_)) => return Err(anyhow!("canal de emparejamiento cerrado")),
        Err(_) => {
            waiters.lock().await.remove(&session_id);
            socket.write_all(b"ERROR TIMEOUT\n").await.ok();
            return Err(anyhow!("timeout esperando al segundo peer"));
        }
    };

    socket.write_all(b"OK\n").await.context("enviando OK")?;
    info!("[{peer_addr}] emparejado (primer peer) session_id={session_id}, iniciando relay");

    relay(socket, peer_socket, &session_id).await
}

/// Copia bytes en ambas direcciones hasta que un lado cierre.
async fn relay(mut a: TcpStream, mut b: TcpStream, session_id: &str) -> Result<()> {
    match tokio::io::copy_bidirectional(&mut a, &mut b).await {
        Ok((from_a, from_b)) => {
            info!(
                "session_id={session_id} finalizada: {from_a} bytes A->B, {from_b} bytes B->A"
            );
            Ok(())
        }
        Err(e) => Err(anyhow!("error durante el relay: {e}")),
    }
}
