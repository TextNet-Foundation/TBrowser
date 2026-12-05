use anyhow::Result;
use async_trait::async_trait;

use crate::core::client_error as ce;
use url::Url;

use crate::network::base::{
    FetchOptions, FrameKind, ProgressCallback, ProtocolVersion, Response, TextProtocol,
};
use crate::network::negotiate::{self, Endpoint, Target};
use crate::network::protocol;
use crate::network::transport;

pub struct TbipClient;

fn redirect_target(
    current: &str,
    wire: &protocol::WireResponse,
    options: &FetchOptions,
    remaining: &mut u32,
) -> Result<Option<String>> {
    if wire.code != 21 || !options.follow_redirects {
        return Ok(None);
    }

    let Some(location) = wire.headers.get("location") else {
        return Ok(None);
    };

    if *remaining == 0 {
        return Err(ce::cerr(ce::proto(7), "Too many redirects"));
    }

    let base =
        Url::parse(current).map_err(|_| ce::cerr(ce::proto(6), "Invalid redirect base URL"))?;

    let joined = base.join(location).map_err(|_| {
        ce::cerr(
            ce::proto(6),
            format!("Invalid redirect location: {location}"),
        )
    })?;

    *remaining -= 1;
    Ok(Some(joined.to_string()))
}

#[async_trait]
impl TextProtocol for TbipClient {
    async fn fetch(
        &self,
        url: &str,
        progress: Option<&ProgressCallback>,
        options: &FetchOptions,
    ) -> anyhow::Result<Response> {
        let mut current = url.to_string();
        let mut remaining = options.max_redirects;

        loop {
            let mut target = Target::parse(&current)?;

            if let Some(transport) = options.force_transport {
                target.transport = transport;
            }
            let endpoint = resolve_endpoint(&target, options).await?;

            let raw = send(&endpoint, &target, progress, options).await?;
            let wire = protocol::parse_response(&raw, ce::proto(5))?;

            if let Some(next) = redirect_target(&current, &wire, options, &mut remaining)? {
                current = next;
                continue;
            }

            let decoded = protocol::decode_body(&wire.headers, &wire.body, ce::proto(5))?;

            let mut headers = wire.headers;

            headers
                .entry("content-type".to_string())
                .or_insert_with(|| "application/octet-stream".to_string());

            let content_encoding = headers.get("content-encoding").cloned();
            let source_content_length = protocol::header_u64(&headers, "source-content-length");
            let file_sha256 = headers.get("file-sha256").cloned();

            return Ok(Response {
                status_line: wire.status_line,
                status_code: wire.code,
                status_name: wire.name,
                headers,
                body: decoded,
                text: String::new(),
                transport: endpoint.transport,
                version: endpoint.version,
                content_encoding,
                source_content_length,
                file_sha256,
            });
        }
    }
}

async fn send(
    endpoint: &Endpoint,
    target: &Target,
    progress: Option<&ProgressCallback>,
    options: &FetchOptions,
) -> Result<Vec<u8>> {
    let request = protocol::build_request(
        "TBIP",
        endpoint.version,
        "GET",
        &endpoint.host,
        &target.path_query,
        None,
        &[],
    );

    transport::exchange(
        &endpoint.host,
        endpoint.port,
        &request,
        FrameKind::Protocol,
        endpoint.transport,
        options.timeout_secs,
        options.ssh_key_store.clone(),
        progress,
    )
    .await
    .map_err(|error| ce::attach_context(error, endpoint.transport, Some(endpoint.version)))
}

async fn resolve_endpoint(target: &Target, options: &FetchOptions) -> Result<Endpoint> {
    if let Some(port) = target.direct_port {
        return Ok(Endpoint {
            host: target.host.clone(),
            port,
            version: ProtocolVersion::V2,
            transport: target.transport,
        });
    }

    negotiate::negotiate(target, options).await
}
