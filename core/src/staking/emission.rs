use crate::Amount;

/// The first year pays this much, and every later one a tenth less.
const FIRST_YEAR: Amount = Amount::from_units(101_500_000 * Amount::ONE_KISI.units());
/// The last one pays whatever is left, so that the total supply is reached exactly.
const YEARS: u64 = 40;
const YEAR_SECONDS: u64 = 365 * 24 * 60 * 60;

/// Everything that validators and the community pool have received together
/// `seconds` after the first reward. `available` is what will ever be paid.
///
/// Always computed from the start, so rounding errors never add up.
pub fn emitted_after(seconds: u64, available: Amount) -> Amount {
    let (year, second) = (seconds / YEAR_SECONDS, seconds % YEAR_SECONDS);
    if year >= YEARS {
        return available;
    }
    let available = available.units();
    let (mut paid, mut next) = (0, FIRST_YEAR.units());
    for _ in 0..year {
        paid += next.min(available - paid);
        next = next * 9 / 10;
    }
    let left = available - paid;
    let this_year = if year + 1 == YEARS {
        left
    } else {
        next.min(left)
    };
    // Far below the limits of u128: a billion KISI times the seconds of a year
    let share = this_year * u128::from(second) / u128::from(YEAR_SECONDS);
    Amount::from_units(paid + share)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AVAILABLE: Amount = Amount::from_units(999_000_000 * Amount::ONE_KISI.units());

    fn year(number: u64) -> Amount {
        let end = |years| emitted_after(years * YEAR_SECONDS, AVAILABLE);
        end(number).checked_sub(end(number - 1)).unwrap()
    }

    #[test]
    fn pays_exactly_the_total_supply() {
        assert_eq!(emitted_after(0, AVAILABLE), Amount::ZERO);
        let last = YEARS * YEAR_SECONDS;
        assert!(emitted_after(last - 1, AVAILABLE) < AVAILABLE);
        for seconds in [last, last + 1, u64::MAX] {
            assert_eq!(emitted_after(seconds, AVAILABLE), AVAILABLE);
        }
    }

    /// The last year pays everything that is left evenly, not at its end.
    #[test]
    fn never_jumps() {
        let last = YEARS * YEAR_SECONDS;
        for available in [AVAILABLE, Amount::TOTAL_SUPPLY] {
            let before = emitted_after(last - 1, available);
            let rest = available.checked_sub(before).unwrap();
            assert!(rest < Amount::ONE_KISI);
        }
    }

    #[test]
    fn falls_by_a_tenth_every_year() {
        assert_eq!(year(1).to_string(), "101500000");
        assert_eq!(year(2).to_string(), "91350000");
        assert_eq!(year(3).to_string(), "82215000");
        let years: Vec<_> = (1..=YEARS).map(year).collect();
        assert!(years.windows(2).all(|two| two[1] < two[0]));
        // Smaller than its predecessor times 0.9, because the genesis took a part
        let last = years.last().unwrap().units() / Amount::ONE_KISI.units();
        assert_eq!(last, 669_551);
        let day = emitted_after(24 * 60 * 60, AVAILABLE);
        assert_eq!(day.units() / Amount::ONE_KISI.units(), 278_082);
    }

    /// A network that starts with almost everything has little left to pay.
    #[test]
    fn never_pays_more_than_there_is() {
        for available in [0, 1, 150_000_000 * Amount::ONE_KISI.units()] {
            let available = Amount::from_units(available);
            let mut previous = Amount::ZERO;
            for step in 0..=YEARS * 4 {
                let paid = emitted_after(step * YEAR_SECONDS / 4, available);
                assert!(paid >= previous && paid <= available);
                previous = paid;
            }
            assert_eq!(previous, available);
        }
    }
}
