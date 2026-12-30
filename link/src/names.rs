//! The names of relays, asked for as every other program on the device asks
//! for one. iroh reads the system's settings itself and asks the servers
//! that stand there: on a phone it cannot read them and would ask public
//! ones, and a network's own names, as those of a VPN, it would not find.

use iroh::dns::{BoxIter, DnsError, Resolver, TxtRecordData};
use n0_error::{AnyError, e};
use n0_future::boxed::BoxFuture;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Debug)]
pub struct Names;

fn ask<T: Send + 'static>(host: String, of: fn(IpAddr) -> Option<T>) -> BoxFuture<Result<BoxIter<T>, DnsError>> {
    Box::pin(async move {
        let found = tokio::net::lookup_host((host, 0)).await.map_err(|why| DnsError::from(AnyError::from_std(why)))?;
        let found: Vec<T> = found.filter_map(|at| of(at.ip())).collect();
        if found.is_empty() {
            return Err(e!(DnsError::NoResponse));
        }
        Ok(Box::new(found.into_iter()) as BoxIter<T>)
    })
}

impl Resolver for Names {
    fn lookup_ipv4(&self, host: String) -> BoxFuture<Result<BoxIter<Ipv4Addr>, DnsError>> {
        ask(host, |ip| match ip {
            IpAddr::V4(ip) => Some(ip),
            IpAddr::V6(_) => None,
        })
    }

    fn lookup_ipv6(&self, host: String) -> BoxFuture<Result<BoxIter<Ipv6Addr>, DnsError>> {
        ask(host, |ip| match ip {
            IpAddr::V6(ip) => Some(ip),
            IpAddr::V4(_) => None,
        })
    }

    /// Nothing here is found by one.
    fn lookup_txt(&self, _: String) -> BoxFuture<Result<BoxIter<TxtRecordData>, DnsError>> {
        Box::pin(async { Err(e!(DnsError::NoResponse)) })
    }

    fn clear_cache(&self) {}

    fn reset(&self) -> Box<dyn Resolver> {
        Box::new(Self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_name_is_found_as_the_system_finds_it() {
        let found: Vec<_> = Names.lookup_ipv4("localhost".into()).await.unwrap().collect();
        assert!(found.contains(&Ipv4Addr::LOCALHOST), "{found:?}");
        assert!(Names.lookup_ipv4("nowhere.invalid".into()).await.is_err());
    }
}
