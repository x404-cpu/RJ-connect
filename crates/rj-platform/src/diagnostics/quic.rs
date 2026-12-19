use std::{net::UdpSocket, sync::Arc, time::Duration};

use quinn::{
    crypto::rustls::QuicClientConfig, rustls, ClientConfig, Endpoint, EndpointConfig, TokioRuntime,
};
use socket2::Type;
use tokio::{runtime::Builder, time::timeout};

use super::{
    dns::NAME,
    network::{bound, TARGET},
    Context, Outcome,
};

pub(super) fn probe(context: &Context<'_>) -> Outcome {
    let socket: UdpSocket = bound(context, Type::DGRAM)?.into();
    socket
        .set_nonblocking(true)
        .map_err(|_| "无法配置 UDP 套接字")?;
    let runtime = Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
        .map_err(|_| "无法初始化 QUIC 检测环境")?;
    runtime.block_on(handshake(socket))
}

async fn handshake(socket: UdpSocket) -> Outcome {
    // Do not change the process-wide TLS provider. A successful handshake must
    // authenticate the server's name and chain before we report QUIC working.
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let mut tls = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_protocol_versions(&[&rustls::version::TLS13])
    .map_err(|_| "无法配置 TLS 1.3")?
    .with_root_certificates(roots)
    .with_no_client_auth();
    tls.alpn_protocols = vec![b"h3".to_vec()];
    let crypto = QuicClientConfig::try_from(tls).map_err(|_| "无法配置 QUIC 加密参数")?;
    let endpoint = Endpoint::new(
        EndpointConfig::default(),
        None,
        socket,
        Arc::new(TokioRuntime),
    )
    .map_err(|_| "无法在有线网卡上初始化 QUIC")?;
    let connecting = endpoint
        .connect_with(ClientConfig::new(Arc::new(crypto)), TARGET.into(), NAME)
        .map_err(|_| "无法向阿里公共 DNS 发起 QUIC 握手")?;

    let connection = timeout(Duration::from_millis(2600), connecting)
        .await
        .map_err(|_| "阿里公共 DNS 的 QUIC 握手超时，请检查 UDP 443 路由")?
        .map_err(|error| match error {
            quinn::ConnectionError::TransportError(_) => {
                "QUIC 协议或 TLS 握手失败，请检查系统时间及代理设置"
            }
            _ => "目标未完成 QUIC 握手，请检查 UDP 443 或代理分流",
        })?;
    connection.close(0u32.into(), b"");
    let _ = timeout(Duration::from_millis(150), endpoint.wait_idle()).await;
    Ok("已通过 UDP 443 与阿里公共 DNS 完成 QUIC 握手")
}
