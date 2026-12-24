use laravel::http::{Next, Request, Response, middleware};

/// Whether to emit HSTS: the public URL is https, or this request reached us
/// over https. `request_is_secure` comes from the framework, which believes
/// `X-Forwarded-Proto` only when it arrives from a `TRUSTED_PROXIES` address.
/// TLS itself is terminated at the proxy/Ingress; the app serves plain HTTP
/// and ships no certificates (see knowledge/security.md).
pub fn hsts_enabled(app_url: &str, request_is_secure: bool) -> bool {
    request_is_secure || app_url.trim().to_ascii_lowercase().starts_with("https://")
}

/// Defense-in-depth headers beyond the framework defaults
/// (X-Frame-Options / X-Content-Type-Options). The app is fully
/// self-contained: no external scripts, fonts, or trackers, so a
/// self-only CSP does not break anything.
#[middleware]
pub async fn add_security_headers(request: Request, next: Next) -> Response {
    let hsts = hsts_enabled(&laravel::config().app.url, request.is_secure());
    let response = next
        .run(request)
        .await
        .with_header(
            "content-security-policy",
            "default-src 'self'; script-src 'self'; style-src 'self'; \
             img-src 'self' data:; font-src 'self'; connect-src 'self'; \
             form-action 'self'; base-uri 'self'; frame-ancestors 'self'",
        )
        .with_header("referrer-policy", "same-origin")
        .with_header(
            "permissions-policy",
            "camera=(), microphone=(), geolocation=()",
        );
    if hsts {
        response.with_header(
            "strict-transport-security",
            "max-age=31536000; includeSubDomains",
        )
    } else {
        response
    }
}

#[cfg(test)]
mod tests {
    use super::hsts_enabled;

    #[test]
    fn hsts_only_for_https() {
        assert!(hsts_enabled("https://tasks.example.com", false));
        assert!(hsts_enabled("http://localhost:8080", true));
        assert!(!hsts_enabled("http://localhost:8080", false));
    }
}
