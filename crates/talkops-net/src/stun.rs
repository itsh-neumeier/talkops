//! Public address of the customer line (RFC 8489 Binding request). The query
//! uses the local VPN address, so it takes the tunnel.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;

const COOKIE: [u8; 4] = [0x21, 0x12, 0xa4, 0x42];

/// Binding request with the transaction ID.
pub fn request(id: &[u8; 12]) -> [u8; 20] {
    let mut out = [0; 20];
    out[1] = 1;
    out[4..8].copy_from_slice(&COOKIE);
    out[8..].copy_from_slice(id);
    out
}

/// The mapped IPv4 address of a success response with the same ID.
pub fn parse(data: &[u8], id: &[u8; 12]) -> Option<Ipv4Addr> {
    if data.len() < 20 || data[..2] != [1, 1] || data[4..8] != COOKIE || data[8..20] != *id {
        return None;
    }
    let mut mapped = None;
    let mut rest = &data[20..];
    while let [t0, t1, l0, l1, tail @ ..] = rest {
        let len = usize::from(u16::from_be_bytes([*l0, *l1]));
        let value = tail.get(..len)?;
        // Family 1 is IPv4.
        if let [_, 1, _, _, a, b, c, d] = *value {
            match (t0, t1) {
                // XOR-MAPPED-ADDRESS: NAT devices do not rewrite it.
                (0, 0x20) => {
                    return Some(Ipv4Addr::new(
                        a ^ COOKIE[0],
                        b ^ COOKIE[1],
                        c ^ COOKIE[2],
                        d ^ COOKIE[3],
                    ));
                }
                (0, 1) => mapped = Some(Ipv4Addr::new(a, b, c, d)),
                _ => {}
            }
        }
        rest = tail.get(len.next_multiple_of(4)..).unwrap_or_default();
    }
    mapped
}

pub async fn public_address(local: Ipv4Addr, server: SocketAddr) -> Result<Ipv4Addr, String> {
    let socket = tokio::net::UdpSocket::bind(SocketAddrV4::new(local, 0))
        .await
        .map_err(|e| format!("cannot use the local VPN address: {e}"))?;
    // Accept answers of this server only.
    socket
        .connect(server)
        .await
        .map_err(|e| format!("no path to the STUN server: {e}"))?;
    let mut id = [0; 12];
    id.copy_from_slice(&uuid::Uuid::new_v4().as_bytes()[..12]);
    let mut buf = [0; 1500];
    let mut last = "the STUN server did not answer".to_owned();
    for _ in 0..3 {
        if let Err(e) = socket.send(&request(&id)).await {
            last = format!("no path to the STUN server: {e}");
        }
        let answer = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                match socket.recv(&mut buf).await {
                    Ok(n) => {
                        if let Some(addr) = parse(&buf[..n], &id) {
                            return Ok(addr);
                        }
                    }
                    Err(e) => return Err(e),
                }
            }
        })
        .await;
        match answer {
            Ok(Ok(addr)) => return Ok(addr),
            Ok(Err(e)) => {
                last = format!("the STUN query failed: {e}");
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            Err(_) => {}
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(id: &[u8; 12], attrs: &[u8]) -> Vec<u8> {
        let mut out = vec![1, 1, 0, attrs.len() as u8];
        out.extend(COOKIE);
        out.extend(id);
        out.extend(attrs);
        out
    }

    #[test]
    fn reads_both_address_attributes() {
        let id = [7; 12];
        let plain = [0, 1, 0, 8, 0, 1, 1, 2, 203, 0, 113, 5];
        assert_eq!(
            parse(&answer(&id, &plain), &id),
            Some(Ipv4Addr::new(203, 0, 113, 5))
        );
        // SOFTWARE with padding, MAPPED-ADDRESS, then XOR-MAPPED-ADDRESS.
        let mut attrs = vec![0x80, 0x22, 0, 3, b'a', b'b', b'c', 0];
        attrs.extend([0, 1, 0, 8, 0, 1, 1, 2, 10, 0, 0, 1]);
        attrs.extend([
            0,
            0x20,
            0,
            8,
            0,
            1,
            1,
            2,
            203 ^ 0x21,
            0x12,
            113 ^ 0xa4,
            5 ^ 0x42,
        ]);
        assert_eq!(
            parse(&answer(&id, &attrs), &id),
            Some(Ipv4Addr::new(203, 0, 113, 5))
        );
    }

    #[test]
    fn rejects_foreign_and_broken_answers() {
        let id = [7; 12];
        let plain = [0, 1, 0, 8, 0, 1, 1, 2, 203, 0, 113, 5];
        assert_eq!(parse(&answer(&[8; 12], &plain), &id), None);
        assert_eq!(parse(&answer(&id, &[0, 1, 0, 200, 0]), &id), None);
        assert_eq!(parse(&answer(&id, &[]), &id), None);
        assert_eq!(parse(&request(&id), &id), None);
        assert_eq!(parse(&[], &id), None);
    }

    #[tokio::test]
    async fn queries_a_server() {
        let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let addr = server.local_addr().unwrap();
        tokio::spawn(async move {
            let mut buf = [0; 100];
            let (_, peer) = server.recv_from(&mut buf).await.unwrap();
            let id: [u8; 12] = buf[8..20].try_into().unwrap();
            let plain = [0, 1, 0, 8, 0, 1, 1, 2, 198, 51, 100, 7];
            server.send_to(&answer(&id, &plain), peer).await.unwrap();
        });
        assert_eq!(
            public_address(Ipv4Addr::LOCALHOST, addr).await,
            Ok(Ipv4Addr::new(198, 51, 100, 7))
        );
    }
}
