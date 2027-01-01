use std::{
    collections::BTreeMap,
    net::{IpAddr, Ipv6Addr},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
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

/// Places for what goes on at the same time, such as open connections or the bytes of answers
/// that are on their way. Nobody can take all of them alone.
pub struct Places {
    /// For everybody together.
    all: usize,
    /// For one visitor.
    each: usize,
    /// How many each visitor has now. Nobody is in it without any.
    taken: Mutex<BTreeMap<IpAddr, usize>>,
}

/// Free again as soon as this is dropped.
pub struct Place {
    places: Arc<Places>,
    visitor: IpAddr,
    count: usize,
}

impl Places {
    pub fn new(all: usize, each: usize) -> Arc<Self> {
        Arc::new(Self {
            all,
            each,
            taken: Mutex::default(),
        })
    }

    /// `None` if there is none left for this visitor.
    pub fn take(self: &Arc<Self>, visitor: IpAddr) -> Option<Place> {
        self.take_many(visitor, 1)
    }

    pub fn take_many(self: &Arc<Self>, visitor: IpAddr, count: usize) -> Option<Place> {
        let visitor = household(visitor);
        let mut taken = self.taken();
        let own = taken.get(&visitor).copied().unwrap_or(0);
        if own + count > self.each || taken.values().sum::<usize>() + count > self.all {
            return None;
        }
        taken.insert(visitor, own + count);
        Some(Place {
            places: self.clone(),
            visitor,
            count,
        })
    }

    fn taken(&self) -> MutexGuard<'_, BTreeMap<IpAddr, usize>> {
        self.taken.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut taken = self.places.taken();
        match taken.get_mut(&self.visitor) {
            Some(own) if *own > self.count => *own -= self.count,
            _ => {
                taken.remove(&self.visitor);
            }
        }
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
    fn nobody_takes_all_places() {
        let places = Places::new(3, 2);
        let [a, b, c] = ["10.0.0.1", "10.0.0.2", "10.0.0.3"].map(|text| text.parse().unwrap());
        let first = places.take(a).unwrap();
        let _second = places.take(a).unwrap();
        assert!(places.take(a).is_none(), "more than one visitor may have");
        let other = places.take(b).unwrap();
        assert!(places.take(c).is_none(), "more than there are");
        drop(first);
        assert!(places.take(a).is_some());
        drop(other);
        assert_eq!(places.taken().len(), 1);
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
