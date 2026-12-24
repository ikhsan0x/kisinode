use std::{
    collections::BTreeMap,
    net::{IpAddr, Ipv6Addr},
    time::Duration,
};

/// Every visitor may use this share of the time of the node in the long run...
const SHARE: u32 = 10;
/// ...and this much at once.
const SAVINGS: Duration = Duration::from_secs(3);
/// Counts even for a request that needs no time, since the answer has a price too.
const MINIMUM: Duration = Duration::from_millis(3);
/// Visitors to remember.
const MAX_VISITORS: usize = 10_000;

/// Gives every visitor a budget of computing time. Counting requests would not be
/// fair, because some take a thousand times longer than others.
#[derive(Default)]
pub struct Limiter {
    /// When each visitor will have its full savings again.
    full_at: BTreeMap<IpAddr, Duration>,
}

impl Limiter {
    /// `now` is the time since any fixed moment.
    pub fn may_ask(&self, visitor: IpAddr, now: Duration) -> bool {
        let full_at = self.full_at.get(&household(visitor));
        full_at.is_none_or(|full_at| full_at.saturating_sub(now) < SAVINGS * SHARE)
    }

    /// Has to be called after every request.
    pub fn charge(&mut self, visitor: IpAddr, spent: Duration, now: Duration) {
        if self.full_at.len() >= MAX_VISITORS {
            self.full_at.retain(|_, full_at| *full_at > now);
        }
        let full_at = self.full_at.entry(household(visitor)).or_default();
        *full_at = (*full_at).max(now) + spent.max(MINIMUM) * SHARE;
    }
}

/// One customer of a provider usually has 2^64 addresses of IPv6.
fn household(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(address) => {
            let prefix = u128::from(address) >> 64 << 64;
            Ipv6Addr::from(prefix).into()
        }
        address => address,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn slow_requests_use_up_the_budget_sooner() {
        let mut limiter = Limiter::default();
        let [a, b] = ["10.0.0.1", "10.0.0.2"].map(|text| text.parse().unwrap());
        for _ in 0..3 {
            assert!(limiter.may_ask(a, SECOND));
            limiter.charge(a, SECOND, SECOND);
        }
        assert!(!limiter.may_ask(a, SECOND));
        assert!(limiter.may_ask(b, SECOND));
        // A tenth of the time comes back
        assert!(!limiter.may_ask(a, SECOND));
        assert!(limiter.may_ask(a, SECOND * 2));
        limiter.charge(a, SECOND, SECOND * 2);
        assert!(!limiter.may_ask(a, SECOND * 11));
        assert!(limiter.may_ask(a, SECOND * 12));

        let mut quick = 0;
        while limiter.may_ask(b, SECOND) {
            limiter.charge(b, Duration::ZERO, SECOND);
            quick += 1;
        }
        assert_eq!(quick, 1_000);
    }

    #[test]
    fn neighbors_in_ipv6_share_a_budget() {
        let mut limiter = Limiter::default();
        let parse = |text: &str| text.parse::<IpAddr>().unwrap();
        limiter.charge(parse("2001:db8::1"), SECOND * 3, SECOND);
        assert!(!limiter.may_ask(parse("2001:db8::ffff:2"), SECOND));
        assert!(limiter.may_ask(parse("2001:db8:0:1::1"), SECOND));
        limiter.charge(parse("::ffff:10.0.0.1"), SECOND * 3, SECOND);
        assert!(!limiter.may_ask(parse("10.0.0.1"), SECOND));
    }

    #[test]
    fn remembers_only_so_many_visitors() {
        let mut limiter = Limiter::default();
        for number in 0..30_000u32 {
            let visitor = std::net::Ipv4Addr::from(number).into();
            limiter.charge(
                visitor,
                Duration::ZERO,
                Duration::from_millis(number.into()),
            );
        }
        assert!(limiter.full_at.len() <= MAX_VISITORS);
    }
}
