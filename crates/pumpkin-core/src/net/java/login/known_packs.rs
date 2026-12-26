#[allow(clippy::wildcard_imports)]
use super::*;

impl PendingConnection {
    /// Registries and tags are sent in the 26.3 format; for older clients the multiversion
    /// plugin rewrites them in `JavaConnectionPacketSentEvent`.
    pub async fn handle_known_packs(&mut self, server: &Server) {
        let packets = server.datapack_manager.encoded_known_packs_packets();
        for packet_data in packets.iter() {
            self.send_packet_bytes_now(packet_data.clone()).await;
        }
        self.finish_config_sent = true;
        self.send_packet_now(&CFinishConfig).await;
    }
}
