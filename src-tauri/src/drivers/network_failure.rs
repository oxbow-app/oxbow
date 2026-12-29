//! Why a connection to a server failed, read from the operating system's error, so drivers report the same
//! `UnreachableReason` for the same failure.

use std::io;

use crate::domain::UnreachableReason;

/// The text std gives a failed name lookup on Unix (`getaddrinfo`), which has no `ErrorKind` of its own.
const LOOKUP_FAILED: &str = "failed to lookup address information";
/// tokio-postgres's error when a name resolves to no address at all.
const NO_ADDRESSES: &str = "could not resolve any addresses";
/// Windows' `WSAHOST_NOT_FOUND` and `WSANO_DATA`: the name is unknown, or has no address.
const WINDOWS_NAME_NOT_FOUND: [i32; 2] = [11001, 11004];

pub(crate) fn unreachable_reason(error: &io::Error) -> UnreachableReason {
    match error.kind() {
        io::ErrorKind::ConnectionRefused => return UnreachableReason::Refused,
        io::ErrorKind::TimedOut => return UnreachableReason::TimedOut,
        _ => {}
    }
    let message = error.to_string();
    let name_not_found = message.starts_with(LOOKUP_FAILED)
        || message == NO_ADDRESSES
        || error
            .raw_os_error()
            .is_some_and(|code| WINDOWS_NAME_NOT_FOUND.contains(&code));
    if name_not_found {
        return UnreachableReason::HostNotFound;
    }
    UnreachableReason::Other
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::unreachable_reason;
    use crate::domain::UnreachableReason;

    #[test]
    fn a_refused_connection_is_refused() {
        let error = io::Error::new(io::ErrorKind::ConnectionRefused, "Connection refused");

        assert_eq!(unreachable_reason(&error), UnreachableReason::Refused);
    }

    #[test]
    fn a_connect_timeout_is_timed_out() {
        let error = io::Error::new(io::ErrorKind::TimedOut, "connection timed out");

        assert_eq!(unreachable_reason(&error), UnreachableReason::TimedOut);
    }

    #[test]
    fn a_failed_name_lookup_is_host_not_found() {
        let error = io::Error::other(
            "failed to lookup address information: nodename nor servname provided, or not known",
        );

        assert_eq!(unreachable_reason(&error), UnreachableReason::HostNotFound);
    }

    #[test]
    fn a_name_without_addresses_is_host_not_found() {
        let error = io::Error::new(
            io::ErrorKind::InvalidInput,
            "could not resolve any addresses",
        );

        assert_eq!(unreachable_reason(&error), UnreachableReason::HostNotFound);
    }

    #[test]
    fn windows_host_not_found_is_host_not_found() {
        let error = io::Error::from_raw_os_error(11001);

        assert_eq!(unreachable_reason(&error), UnreachableReason::HostNotFound);
    }

    #[test]
    fn an_unreachable_network_is_other() {
        let error = io::Error::new(io::ErrorKind::NetworkUnreachable, "Network is unreachable");

        assert_eq!(unreachable_reason(&error), UnreachableReason::Other);
    }
}
