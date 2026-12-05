use std::net::SocketAddr;
use std::sync::Arc;

use ensemble::{Ensemble, HumdAddr, HumdKey, PeerCapabilities, PeerConnection, TcpEndpoint, TcpListener};
use tracing::{info, trace, warn};

use crate::peers::PeerConfig;

pub(crate) async fn dial_and_install_peer(
    ens: &Arc<Ensemble>,
    key: &HumdKey,
    peer: &PeerConfig,
    my_caps: &PeerCapabilities,
) -> bool {
    let Some(addr) = peer.hints.iter().find_map(|h| h.strip_prefix("tcp:")) else {
        trace!(peer = %peer.humd_id.short(), "peer.tcp.skip.no_hint");
        return false;
    };
    let mut peer_addr = HumdAddr::new(peer.humd_id);
    for h in &peer.hints {
        peer_addr.hints.push(h.clone());
    }
    match TcpEndpoint::connect(addr, peer_addr, PeerCapabilities::default()).await {
        Ok(conn) => {
            info!(peer = %peer.humd_id.short(), addr, "peer.tcp.dial.ok");
            ens.install(conn as Arc<dyn PeerConnection>, my_caps.clone(), key);
            true
        }
        Err(e) => {
            warn!(peer = %peer.humd_id.short(), addr, err = %e, "peer.tcp.dial.failed");
            false
        }
    }
}

pub(crate) async fn dial_all(
    ens: &Arc<Ensemble>,
    key: &HumdKey,
    peers: &[PeerConfig],
    my_caps: &PeerCapabilities,
) {
    for peer in peers {
        dial_and_install_peer(ens, key, peer, my_caps).await;
    }
}

pub(crate) fn without(peers: &[PeerConfig], reached: &[String]) -> Vec<PeerConfig> {
    peers
        .iter()
        .filter(|p| !reached.contains(&p.humd_id.to_hex()))
        .cloned()
        .collect()
}

pub(crate) async fn spawn_listener(
    addr: &str,
    ens: Arc<Ensemble>,
    key: Arc<HumdKey>,
    my_caps: PeerCapabilities,
) -> anyhow::Result<(SocketAddr, Vec<String>)> {
    let listener = TcpListener::bind(addr).await?;
    let bound = listener.local_addr()?;
    info!(addr = %bound, "peer.tcp.bound");
    let hints = vec![format!("tcp:{bound}")];

    tokio::spawn(async move {
        loop {
            match listener.accept().await {
                Ok(conn) => {
                    info!("peer.tcp.accept.ok");
                    ens.install(conn as Arc<dyn PeerConnection>, my_caps.clone(), &key);
                }
                Err(e) => {
                    warn!(err = %e, "peer.tcp.accept.failed");
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
            }
        }
    });

    Ok((bound, hints))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ensemble::{Ensemble, HumdKey};
    use std::time::Duration;

    #[tokio::test]
    async fn dial_then_accept_meet_via_signed_hello() {
        let a_key = Arc::new(HumdKey::generate());
        let b_key = Arc::new(HumdKey::generate());
        let a_id = a_key.hid();
        let b_id = b_key.hid();

        let ens_a = Arc::new(Ensemble::new(a_id));
        let ens_b = Arc::new(Ensemble::new(b_id));

        let caps = PeerCapabilities::default();

        let (a_addr, a_hints) = spawn_listener("127.0.0.1:0", ens_a.clone(), a_key.clone(), caps.clone())
            .await
            .expect("bind A");

        let peer_a = PeerConfig {
            humd_id: a_id,
            hints: vec![format!("tcp:{a_addr}")],
            alias: None,
        };
        assert_eq!(a_hints, vec![format!("tcp:{a_addr}")]);

        dial_all(&ens_b, &b_key, std::slice::from_ref(&peer_a), &caps).await;

        for _ in 0..100 {
            if ens_a.peers().contains(&b_id) && ens_b.peers().contains(&a_id) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!(
            "peers never met: A.peers={:?} B.peers={:?}",
            ens_a.peers(),
            ens_b.peers()
        );
    }
}
