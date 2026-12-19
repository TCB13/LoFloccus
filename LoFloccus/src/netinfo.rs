//! The addresses shown in the window.

use std::net::{IpAddr, Ipv4Addr};

/// This machine's IPv4 addresses other than loopback, link-local ones last.
pub fn lan_ipv4() -> Vec<Ipv4Addr> {
    let interfaces = if_addrs::get_if_addrs().unwrap_or_default();
    let mut addresses: Vec<Ipv4Addr> = interfaces
        .into_iter()
        .filter_map(|interface| match interface.ip() {
            IpAddr::V4(address) if !address.is_loopback() => Some(address),
            _ => None,
        })
        .collect();
    addresses.sort_by_key(Ipv4Addr::is_link_local);
    addresses
}

/// The text of the `Server:` field and its tooltip. `others` are the addresses
/// listed after `127.0.0.1`: empty unless sharing is on.
pub fn server_labels(port: &str, others: &[Ipv4Addr]) -> (String, String) {
    let urls: Vec<String> = std::iter::once(Ipv4Addr::LOCALHOST)
        .chain(others.iter().copied())
        .map(|address| format!("http://{address}:{port}"))
        .collect();

    let mut text = urls
        .iter()
        .take(2)
        .cloned()
        .collect::<Vec<_>>()
        .join(" or ");
    if urls.len() > 2 {
        text.push_str(" (...)");
    }
    let tooltip = format!("LoFloccus server is running at:\n{}", urls.join("\n"));
    (text, tooltip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        let (text, tooltip) = server_labels("5000", &[]);
        assert_eq!(text, "http://127.0.0.1:5000");
        assert_eq!(
            tooltip,
            "LoFloccus server is running at:\nhttp://127.0.0.1:5000"
        );

        let lan = [Ipv4Addr::new(192, 168, 1, 2)];
        let (text, _) = server_labels("5000", &lan);
        assert_eq!(text, "http://127.0.0.1:5000 or http://192.168.1.2:5000");

        let lan = [Ipv4Addr::new(192, 168, 1, 2), Ipv4Addr::new(10, 0, 0, 1)];
        let (text, tooltip) = server_labels("5000", &lan);
        assert_eq!(
            text,
            "http://127.0.0.1:5000 or http://192.168.1.2:5000 (...)"
        );
        assert!(tooltip.ends_with("\nhttp://10.0.0.1:5000"));
    }
}
