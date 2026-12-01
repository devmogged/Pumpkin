use std::{sync::Arc, time::Duration};

use arc_swap::ArcSwap;
use pumpkin_config::{AdvancedConfiguration, BasicConfiguration, TelemetryConfig};
use pumpkin_core::{
    data::VanillaData,
    net::{
        ClientPlatform, GameProfile, PacketRateLimiter, PlayerConfig,
        java::{JavaClient, pending::PendingConnection},
    },
    server::Server,
};
use pumpkin_data::packet::CURRENT_MC_VERSION;
use pumpkin_protocol::{
    ConnectionState,
    java::{
        client::play::{CLogin, CUpdateTime},
        packet_decoder::TCPNetworkDecoder,
    },
    packet::MultiVersionJavaPacket,
};

#[tokio::test(flavor = "multi_thread")]
async fn java_login_precedes_world_broadcasts() -> Result<(), Box<dyn std::error::Error>> {
    let directory = tempfile::tempdir()?;
    let basic = BasicConfiguration {
        default_level_name: directory
            .path()
            .join("world")
            .to_string_lossy()
            .into_owned(),
        allow_nether: false,
        allow_end: false,
        ..Default::default()
    };
    let mut advanced = AdvancedConfiguration::default();
    advanced.networking.bedrock.online_mode = false;
    let server = Server::new(
        basic,
        advanced,
        TelemetryConfig::default(),
        VanillaData::default(),
        vec![],
    )
    .await?;
    let (transport, peer) = tokio::io::duplex(8192);
    let (read, write) = tokio::io::split(transport);
    let pending = PendingConnection::from_transport(
        Box::new(read),
        Box::new(write),
        "127.0.0.1:25565".parse()?,
        0,
        PacketRateLimiter::new(false, 0.0, 0.0),
        Arc::downgrade(&server),
    );
    let profile = GameProfile {
        id: uuid::Uuid::new_v4(),
        name: "LoginOrder".into(),
        properties: ArcSwap::from_pointee(vec![]),
        profile_actions: None,
    };
    let config = PlayerConfig::default();
    let mut client = JavaClient::from_pending(pending, profile.clone(), config.clone());
    client.connection_state.store(ConnectionState::Play);
    client.start_outgoing_packet_task();
    let (player, world) = server
        .add_player(
            Arc::new(ClientPlatform::Java(client)),
            profile,
            Some(config),
        )
        .ok_or("Player admission failed")?;

    // Run a time sync at the first point where the world can see this player.
    world.broadcast_packet_all(&CUpdateTime {
        game_time: 42,
        clock_updates: Vec::new(),
    });
    let mut decoder = TCPNetworkDecoder::new(tokio::io::BufReader::new(peer));
    let packet = tokio::time::timeout(Duration::from_secs(10), decoder.get_raw_packet()).await;
    let client = player.client.java().ok_or("No Java client")?;
    client.clear_player();
    client.close();
    client.await_tasks().await;
    assert_eq!(packet??.id, CLogin::to_id(CURRENT_MC_VERSION));
    Ok(())
}
