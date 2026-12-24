//! The fake proxy's SOCKS5 side, without a sign-in.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::{Asked, ProxyAnswer, Setup, tunnel};

pub(super) async fn serve(mut stream: TcpStream, setup: Setup) {
    let mut greeting = [0; 2];
    let Ok(_) = stream.read_exact(&mut greeting).await else {
        return;
    };
    let mut methods = vec![0; usize::from(greeting[1])];
    let Ok(_) = stream.read_exact(&mut methods).await else {
        return;
    };
    if setup.answer == ProxyAnswer::NoMethod {
        let _ = stream.write_all(&[5, 0xFF]).await;
        return;
    }
    let Ok(()) = stream.write_all(&[5, 0]).await else {
        return;
    };
    let Some(asked) = socks_target(&mut stream).await else {
        return;
    };
    setup.asked.send_modify(|all| all.push(asked));
    let code = match setup.answer {
        ProxyAnswer::Reply(code) => code,
        ProxyAnswer::Silent => std::future::pending().await,
        _ => 0,
    };
    let mut reply = vec![5, code, 0];
    if setup.answer == ProxyAnswer::BoundName {
        let name = b"proxy.example";
        reply.extend([3, u8::try_from(name.len()).expect("a short name")]);
        reply.extend(name);
    } else {
        reply.extend([1, 127, 0, 0, 1]);
    }
    reply.extend(setup.upstream.port().to_be_bytes());
    let answered = stream.write_all(&reply).await;
    if code == 0 && answered.is_ok() {
        tunnel(stream, setup.upstream).await;
    }
}

async fn socks_target(stream: &mut TcpStream) -> Option<Asked> {
    let mut head = [0; 4];
    stream.read_exact(&mut head).await.ok()?;
    let host = match head[3] {
        1 => {
            let mut octets = [0; 4];
            stream.read_exact(&mut octets).await.ok()?;
            Err(IpAddr::V4(Ipv4Addr::from(octets)))
        }
        4 => {
            let mut octets = [0; 16];
            stream.read_exact(&mut octets).await.ok()?;
            Err(IpAddr::V6(Ipv6Addr::from(octets)))
        }
        _ => {
            let mut name = vec![0; usize::from(stream.read_u8().await.ok()?)];
            stream.read_exact(&mut name).await.ok()?;
            Ok(String::from_utf8(name).ok()?)
        }
    };
    let port = stream.read_u16().await.ok()?;
    Some(match host {
        Ok(name) => Asked::SocksName(name, port),
        Err(address) => Asked::SocksAddress(SocketAddr::new(address, port)),
    })
}
