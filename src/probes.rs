//! Probe the local gateway and the two endpoints in the embedded catalog.

use crate::{
    model::*,
    platform::{Route, echo},
};
use hickory_proto::{
    op::{Message, MessageType, Query, ResponseCode},
    rr::{Name, RecordType},
};
use std::{net::SocketAddr, time::Duration};
use tokio::{
    net::{TcpStream, UdpSocket, lookup_host},
    time::{Instant, timeout},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    Quick,
    Full,
    Monitor,
    Ping,
    Dns,
    Local,
}

impl Plan {
    pub fn label(self) -> &'static str {
        match self {
            Self::Quick => "check",
            Self::Full => "check --full",
            Self::Ping => "ping",
            Self::Dns => "dns",
            Self::Monitor => "monitor",
            Self::Local => "check --local",
        }
    }
}

async fn timed<F: std::future::Future<Output = Result<String, &'static str>>>(
    method: Method,
    target: &str,
    limit: u32,
    f: F,
) -> Sample {
    let start = Instant::now();
    match timeout(Duration::from_millis(limit.into()), f).await {
        Ok(Ok(text)) => Sample::new(
            method,
            target,
            Outcome::Ok,
            Some(start.elapsed().as_secs_f64() * 1000.0),
            &text,
        ),
        Ok(Err(text)) => Sample::new(method, target, Outcome::Failed, None, text),
        Err(_) => Sample::new(method, target, Outcome::Timeout, None, "Délai dépassé"),
    }
}

async fn tcp(addr: SocketAddr, name: &str, limit: u32) -> Sample {
    let method = if addr.is_ipv6() {
        Method::Tcp6
    } else {
        Method::Tcp4
    };
    timed(method, name, limit, async {
        TcpStream::connect(addr)
            .await
            .map_err(|_| "Connexion impossible")?;
        Ok("Connexion établie".into())
    })
    .await
}

async fn system_dns(limit: u32) -> Sample {
    timed(Method::SystemDns, "Système", limit, async {
        let mut hosts = lookup_host((QUERY, 0))
            .await
            .map_err(|_| "Résolution impossible")?;
        if hosts.any(|a| a.is_ipv4()) {
            Ok("Adresse IPv4".into())
        } else {
            Err("Aucune adresse A")
        }
    })
    .await
}

fn query(id: u16) -> Result<Message, &'static str> {
    let mut message = Message::new();
    let q = Query::query(
        Name::from_ascii(QUERY).map_err(|_| "Nom invalide")?,
        RecordType::A,
    );
    message.set_id(id).set_recursion_desired(true).add_query(q);
    Ok(message)
}

fn validate(reply: &[u8], q: &Message) -> Result<(), &'static str> {
    let m = Message::from_vec(reply).map_err(|_| "DNS illisible")?;
    if m.id() != q.id()
        || m.queries() != q.queries()
        || m.message_type() != MessageType::Response
        || m.op_code() != q.op_code()
    {
        return Err("Réponse DNS inattendue");
    }
    if m.truncated() {
        return Err("Réponse tronquée");
    }
    if m.response_code() != ResponseCode::NoError
        || !m
            .answers()
            .iter()
            .any(|r| r.record_type() == RecordType::A && r.name() == q.queries()[0].name())
    {
        return Err("Pas de réponse A exploitable");
    }
    Ok(())
}

async fn udp_dns(addr: SocketAddr, name: &str, limit: u32) -> Sample {
    timed(Method::DnsUdp, name, limit, async {
        let q = query(rand::random())?;
        let bytes = q.to_vec().map_err(|_| "Encodage DNS")?;
        let s = UdpSocket::bind("0.0.0.0:0")
            .await
            .map_err(|_| "Socket indisponible")?;
        s.connect(addr).await.map_err(|_| "Route indisponible")?;
        s.send(&bytes).await.map_err(|_| "Envoi impossible")?;
        let mut buf = [0; 2048];
        let n = s.recv(&mut buf).await.map_err(|_| "Réception impossible")?;
        validate(&buf[..n], &q)?;
        Ok("Réponse A".into())
    })
    .await
}

async fn https(t: &Target, limit: u32) -> Sample {
    // Use one small DNS-over-HTTPS POST, not a download or a speed test.
    timed(Method::Https, &t.name, limit, async {
        let q = query(0)?;
        let url = format!("https://{}/dns-query", t.host);
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_millis(limit.into()))
            .build()
            .map_err(|_| "TLS indisponible")?;
        let mut reply = client
            .post(url)
            .header("Content-Type", "application/dns-message")
            .header("Accept", "application/dns-message")
            .body(q.to_vec().map_err(|_| "Encodage DNS")?)
            .send()
            .await
            .map_err(|_| "Échec HTTPS ou résolution")?;
        if reply.status() != reqwest::StatusCode::OK {
            return Err("Statut HTTP inattendu");
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = reply.chunk().await.map_err(|_| "Lecture HTTPS")? {
            if bytes.len() + chunk.len() > 4096 {
                return Err("Réponse trop longue");
            }
            bytes.extend_from_slice(&chunk);
        }
        validate(&bytes, &q)?;
        Ok("HTTP 200 et réponse A".into())
    })
    .await
}

async fn remote(plan: Plan, t: &Target, ms: u32, first: bool) -> Vec<Sample> {
    if plan == Plan::Local {
        return vec![];
    }
    if plan == Plan::Dns {
        return vec![udp_dns((t.ipv4, 53).into(), &t.name, ms).await];
    }
    let ping = echo(t.ipv4, None, ms, &t.name);
    if plan == Plan::Ping {
        return vec![ping.await];
    }
    let (i, tcp4) = tokio::join!(ping, tcp((t.ipv4, 443).into(), &t.name, ms));
    let mut v = vec![i, tcp4];
    if plan == Plan::Full || (plan == Plan::Quick && first) {
        let (v6, web) = tokio::join!(tcp((t.ipv6, 443).into(), &t.name, ms), https(t, ms));
        v.extend([v6, web]);
    }
    if plan == Plan::Full {
        v.push(udp_dns((t.ipv4, 53).into(), &t.name, ms).await)
    }
    v
}

pub async fn round(plan: Plan, meta: &Meta, route: &Route, first: bool) -> Round {
    let millis = meta.settings.timeout_ms;
    let at_ms = now();
    let local = async {
        if plan == Plan::Dns {
            return None;
        }
        Some(match route.gateway {
            Some(ip) => echo(ip, None, millis, GATEWAY).await,
            None => Sample::na(Method::Icmp4, GATEWAY, "Aucune passerelle IPv4 identifiée"),
        })
    };
    let dns = async {
        if matches!(plan, Plan::Quick | Plan::Full | Plan::Dns) {
            Some(system_dns(millis).await)
        } else {
            None
        }
    };
    let [a, b] = meta.catalog.targets.as_slice() else {
        return Round {
            at_ms,
            samples: vec![],
        };
    };
    let (gateway, system, one, two) = tokio::join!(
        local,
        dns,
        remote(plan, a, millis, first),
        remote(plan, b, millis, first)
    );
    let samples = gateway
        .into_iter()
        .chain(one)
        .chain(two)
        .chain(system)
        .collect();
    Round { at_ms, samples }
}

pub async fn trace_hop(meta: &Meta, ttl: u8) -> Round {
    let at_ms = now();
    let t = &meta.catalog.targets[1];
    Round {
        at_ms,
        samples: vec![echo(t.ipv4, Some(ttl), meta.settings.timeout_ms, &t.name).await],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hickory_proto::rr::{RData, Record, rdata::A};

    #[tokio::test]
    async fn loopback_tcp() {
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let addr = socket.local_addr().unwrap();

        // Reserve the port without listening. Windows may retry past the deadline.
        let closed = tcp(addr, "test", 500).await;
        assert!(
            matches!(closed.outcome, Outcome::Failed | Outcome::Timeout),
            "{closed:?}"
        );
        assert!(closed.ms.is_none());

        let _listener = socket.listen(1).unwrap();
        let open = tcp(addr, "test", 1000).await;
        assert_eq!(open.outcome, Outcome::Ok, "{open:?}");
        assert!(open.ms.is_some());
    }

    #[tokio::test]
    async fn tcp_error_and_timeout_are_distinct() {
        let refused = std::future::ready(Err("Connexion impossible"));
        let failed = timed(Method::Tcp4, "test", 500, refused).await;
        assert_eq!(failed.outcome, Outcome::Failed);
        assert!(failed.ms.is_none());

        let pending = std::future::pending();
        let timeout = timed(Method::Tcp4, "test", 10, pending).await;
        assert_eq!(timeout.outcome, Outcome::Timeout);
        assert!(timeout.ms.is_none());
    }

    #[tokio::test]
    async fn loopback_udp() {
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let addr = socket.local_addr().unwrap();
        let task = tokio::spawn(async move {
            let mut buf = [0; 1024];
            let (n, peer) = socket.recv_from(&mut buf).await.unwrap();
            let mut msg = Message::from_vec(&buf[..n]).unwrap();
            let name = msg.queries()[0].name().clone();
            msg.set_message_type(MessageType::Response)
                .add_answer(Record::from_rdata(name, 20, RData::A(A::new(127, 0, 0, 1))));
            socket.send_to(&msg.to_vec().unwrap(), peer).await.unwrap();
        });
        assert_eq!(udp_dns(addr, "test", 1500).await.outcome, Outcome::Ok);
        task.await.unwrap();
    }

    #[tokio::test]
    async fn silence_is_a_timeout() {
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        assert_eq!(
            udp_dns(socket.local_addr().unwrap(), "test", 35)
                .await
                .outcome,
            Outcome::Timeout
        );
    }

    #[test]
    fn wrong_or_broken_reply() {
        let q = query(1).unwrap();
        assert!(validate(&[0, 1, 2], &q).is_err());
        assert!(validate(&query(3).unwrap().to_vec().unwrap(), &q).is_err());
    }
}
