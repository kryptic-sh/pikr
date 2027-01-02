//! Exchange rates: read from a cache on disk at once, refreshed from the
//! network on a background thread so calc never waits for it.
//!
//! Fiat rates are the European Central Bank's daily reference rates
//! ([`ECB_URL`]), quoted against the euro; crypto prices are CoinGecko's, in
//! euros ([`COINGECKO_URL`]). Both are fetched with the system's `curl`, so
//! pikr carries no TLS stack of its own; without `curl`, or offline, the
//! cached rates stay in use and a first run has none.

use std::collections::HashMap;
use std::path::{
    Path,
    PathBuf,
};
use std::process::{
    Command,
    Stdio,
};
use std::sync::mpsc;
use std::time::{
    Duration,
    SystemTime,
    UNIX_EPOCH,
};

use num_rational::BigRational;
use num_traits::{
    Signed,
    Zero,
};
use serde::{
    Deserialize,
    Serialize,
};

use super::number::decimal;

/// The ECB's reference rates for the latest working day, in EUR.
const ECB_URL: &str = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml";

/// CoinGecko's public price endpoint (no key); the coin ids are appended.
const COINGECKO_URL: &str = "https://api.coingecko.com/api/v3/simple/price?vs_currencies=eur&ids=";

/// How old cached rates may get before a refresh. The ECB publishes once a
/// working day, around 16:00 CET; crypto prices move all day, and the
/// public CoinGecko endpoint allows a few requests a minute.
const ECB_MAX_AGE: Duration = Duration::from_secs(12 * 60 * 60);
const COINGECKO_MAX_AGE: Duration = Duration::from_secs(15 * 60);

/// How long a fetch may take before `curl` gives up.
const FETCH_TIMEOUT_SECS: &str = "15";

/// The most bytes a rates response is read to; both are a few KB.
const RESPONSE_MAX_BYTES: u64 = 1024 * 1024;

/// Currencies whose amounts have no minor unit (ISO 4217 exponent 0), shown
/// without decimals.
const WHOLE_CURRENCIES: &[&str] = &["JPY", "KRW", "ISK"];

/// Decimals a fiat amount is shown with, and a crypto one (a bitcoin's
/// smallest unit, the satoshi, is 10^-8).
const FIAT_DECIMALS: u32 = 2;
const CRYPTO_DECIMALS: u32 = 8;

/// Currency symbols and the code each stands for, where the symbol is not
/// shared by several currencies in everyday use.
const SYMBOLS: &[(&str, &str)] = &[
    ("€", "EUR"),
    ("$", "USD"),
    ("£", "GBP"),
    ("¥", "JPY"),
    ("₹", "INR"),
];

/// The coins calc prices: CoinGecko's id for each, and its ticker.
const COINS: &[(&str, &str)] = &[
    ("bitcoin", "BTC"),
    ("ethereum", "ETH"),
    ("tether", "USDT"),
    ("binancecoin", "BNB"),
    ("solana", "SOL"),
    ("ripple", "XRP"),
    ("usd-coin", "USDC"),
    ("cardano", "ADA"),
    ("dogecoin", "DOGE"),
    ("tron", "TRX"),
    ("the-open-network", "TON"),
    ("avalanche-2", "AVAX"),
    ("polkadot", "DOT"),
    ("chainlink", "LINK"),
    ("litecoin", "LTC"),
    ("bitcoin-cash", "BCH"),
    ("stellar", "XLM"),
    ("monero", "XMR"),
    ("cosmos", "ATOM"),
    ("shiba-inu", "SHIB"),
];

/// Where a rate comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Ecb,
    CoinGecko,
}

impl Source {
    fn cache_name(self) -> &'static str {
        match self {
            Self::Ecb => "rates-ecb.toml",
            Self::CoinGecko => "rates-coingecko.toml",
        }
    }

    fn max_age(self) -> Duration {
        match self {
            Self::Ecb => ECB_MAX_AGE,
            Self::CoinGecko => COINGECKO_MAX_AGE,
        }
    }

    fn url(self) -> String {
        match self {
            Self::Ecb => ECB_URL.to_owned(),
            Self::CoinGecko => {
                let ids: Vec<&str> = COINS.iter().map(|(id, _)| *id).collect();
                format!("{COINGECKO_URL}{}", ids.join(","))
            }
        }
    }

    /// The rates in a response from this source, as euros per unit.
    fn parse(self, body: &str) -> Option<(Option<String>, HashMap<String, String>)> {
        match self {
            Self::Ecb => {
                let (date, rates) = parse_ecb(body)?;
                Some((Some(date).filter(|d| !d.is_empty()), rates))
            }
            Self::CoinGecko => Some((None, parse_coingecko(body)?)),
        }
    }
}

/// One source's rates: euros per unit of each currency.
#[derive(Clone, Debug, Default)]
struct Table {
    euros: HashMap<String, BigRational>,
    /// The day the source dates them (the ECB's), if provided.
    date: Option<String>,
    /// Seconds since the Unix epoch when they were fetched, if known.
    fetched: Option<u64>,
}

/// The rates calc converts money with.
#[derive(Clone, Debug, Default)]
pub struct Rates {
    fiat: Table,
    crypto: Table,
}

impl Rates {
    /// The currency named `name` (`USD`, `usd`, `$`, `BTC`): its code, the
    /// euros one unit of it is worth, and where that came from, if there is
    /// a rate for it. The euro needs none.
    pub fn currency(&self, name: &str) -> Option<(String, BigRational, Source)> {
        let code = SYMBOLS
            .iter()
            .find(|(symbol, _)| *symbol == name)
            .map_or_else(|| name.to_ascii_uppercase(), |(_, code)| (*code).to_owned());
        if code == "EUR" {
            return Some((code, BigRational::from_integer(1.into()), Source::Ecb));
        }
        if let Some(euros) = self.fiat.euros.get(&code) {
            return Some((code, euros.clone(), Source::Ecb));
        }
        let euros = self.crypto.euros.get(&code)?;
        Some((code, euros.clone(), Source::CoinGecko))
    }

    /// What the row says about the rates from `sources`, at `now`.
    pub fn note(&self, sources: &[Source], now: SystemTime) -> Option<String> {
        let mut parts = Vec::new();
        if sources.contains(&Source::Ecb)
            && let Some(date) = &self.fiat.date
        {
            parts.push(format!("ECB {date}"));
        }
        if sources.contains(&Source::CoinGecko)
            && let Some(fetched) = self.crypto.fetched
        {
            let fetched = UNIX_EPOCH + Duration::from_secs(fetched);
            let age = now.duration_since(fetched).unwrap_or_default();
            parts.push(format!("CoinGecko {} ago", rough_age(age)));
        }
        (!parts.is_empty()).then(|| format!("rates: {}", parts.join(", ")))
    }
}

/// `age` in the largest whole unit that fits (`3 min`, `2 h`, `5 days`).
fn rough_age(age: Duration) -> String {
    let minutes = age.as_secs() / 60;
    match minutes {
        0 => "moments".to_owned(),
        1..60 => format!("{minutes} min"),
        60..2880 => format!("{} h", minutes / 60),
        _ => format!("{} days", minutes / 1440),
    }
}

/// Decimals an amount in `code` is shown with.
pub fn decimals(code: &str) -> u32 {
    if COINS.iter().any(|(_, ticker)| *ticker == code) {
        CRYPTO_DECIMALS
    } else if WHOLE_CURRENCIES.contains(&code) {
        0
    } else {
        FIAT_DECIMALS
    }
}

fn deserialize_non_empty<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<String>::deserialize(deserializer)?;
    Ok(value.filter(|s| !s.is_empty()))
}

fn deserialize_nonzero<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<u64>::deserialize(deserializer)?;
    Ok(value.filter(|&n| n != 0))
}

/// What a cache file holds.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Cache {
    /// Seconds since the Unix epoch when it was fetched.
    #[serde(
        deserialize_with = "deserialize_nonzero",
        skip_serializing_if = "Option::is_none"
    )]
    fetched: Option<u64>,
    #[serde(
        deserialize_with = "deserialize_non_empty",
        skip_serializing_if = "Option::is_none"
    )]
    date: Option<String>,
    /// The ECB's: units of each currency per euro, as it wrote them.
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    per_euro: HashMap<String, String>,
    /// CoinGecko's: euros per unit of each coin, as it wrote them.
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    euros: HashMap<String, String>,
}

impl Cache {
    fn table(&self) -> Table {
        let mut euros: HashMap<String, BigRational> = self
            .per_euro
            .iter()
            .filter_map(|(code, rate)| Some((code.clone(), positive(rate)?.recip())))
            .collect();
        euros.extend(
            self.euros
                .iter()
                .filter_map(|(code, price)| Some((code.clone(), positive(price)?))),
        );
        Table {
            euros,
            date: self.date.clone(),
            fetched: self.fetched,
        }
    }

    fn is_stale(&self, max_age: Duration, now: SystemTime) -> bool {
        let Some(fetched) = self.fetched else {
            return true;
        };
        let fetched = UNIX_EPOCH + Duration::from_secs(fetched);
        now.duration_since(fetched)
            .map_or(true, |age| age > max_age)
    }
}

/// A rate as written (`1.0812`, `3.85e-06`), if it is a positive decimal.
fn positive(text: &str) -> Option<BigRational> {
    let text = text.trim();
    let (mantissa, exponent) = text
        .split_once(['e', 'E'])
        .map_or((text, Some(0)), |(m, e)| (m, e.parse::<i64>().ok()));
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || !digits(whole) || !digits(fraction) {
        return None;
    }
    let value = decimal(whole, fraction, exponent?)?;
    (value.is_positive() && !value.is_zero()).then_some(value)
}

fn cache_path(source: Source) -> Option<PathBuf> {
    crate::picker::state_file_path(source.cache_name())
}

fn read_cache(path: &Path) -> Option<Cache> {
    toml::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// The cached rates, read now; empty where there are none yet.
pub fn load() -> Rates {
    let table = |source| {
        cache_path(source)
            .and_then(|path| read_cache(&path))
            .map(|cache| cache.table())
            .unwrap_or_default()
    };
    Rates {
        fiat: table(Source::Ecb),
        crypto: table(Source::CoinGecko),
    }
}

/// Starts refreshing whichever cached rates are missing or stale, on a
/// thread of its own. The receiver gets `()` each time new rates are on
/// disk, and sees the sender go when the refresh is over; `None` when no
/// refresh was needed.
pub fn refresh_in_background() -> Option<mpsc::Receiver<()>> {
    let now = SystemTime::now();
    let stale: Vec<(Source, PathBuf)> = [Source::Ecb, Source::CoinGecko]
        .into_iter()
        .filter_map(|source| Some((source, cache_path(source)?)))
        .filter(|(source, path)| {
            read_cache(path).is_none_or(|cache| cache.is_stale(source.max_age(), now))
        })
        .collect();
    if stale.is_empty() {
        return None;
    }
    let (done, landed) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("pikr-rates".into())
        .spawn(move || {
            for (source, path) in stale {
                match refresh(source, &path) {
                    Ok(()) => {
                        let _ = done.send(());
                    }
                    Err(e) => tracing::debug!(error = %e, ?source, "rates not refreshed"),
                }
            }
        });
    if let Err(e) = spawned {
        tracing::debug!(error = %e, "cannot start the exchange-rate refresh");
        return None;
    }
    Some(landed)
}

/// Fetches `source`'s rates and replaces the cache at `path` with them.
fn refresh(source: Source, path: &Path) -> anyhow::Result<()> {
    let body = fetch(&source.url())?;
    let (date, rates) = source
        .parse(&body)
        .ok_or_else(|| anyhow::anyhow!("the response did not parse"))?;
    let fetched = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let mut cache = Cache {
        fetched: Some(fetched),
        date,
        ..Cache::default()
    };
    match source {
        Source::Ecb => cache.per_euro = rates,
        Source::CoinGecko => cache.euros = rates,
    }
    write_atomically(path, &toml::to_string(&cache)?)
}

/// `url`'s body, fetched with the system's `curl`.
fn fetch(url: &str) -> anyhow::Result<String> {
    use std::io::Read;

    let mut command = Command::new("curl");
    command
        .args(["--fail", "--silent", "--show-error", "--location"])
        .args(["--proto", "=https", "--max-time", FETCH_TIMEOUT_SECS, url])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: pikr is a windowed program, and a console
        // program it starts would otherwise open a console window.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn()?;
    let mut body = String::new();
    child
        .stdout
        .take()
        .ok_or_else(|| anyhow::anyhow!("no stdout from curl"))?
        .take(RESPONSE_MAX_BYTES)
        .read_to_string(&mut body)?;
    let status = child.wait()?;
    anyhow::ensure!(status.success(), "curl exited with {status}");
    Ok(body)
}

/// Writes `text` to a fresh temporary sibling of `path` and renames it into
/// place, so neither a reader nor another writer racing on the same path sees
/// half a file, even when pikr exits mid-write.
fn write_atomically(path: &Path, text: &str) -> anyhow::Result<()> {
    use std::io::Write;
    use std::sync::atomic::{
        AtomicU64,
        Ordering,
    };
    static SEQ: AtomicU64 = AtomicU64::new(0);

    if let Some(dir) = path.parent()
        && !dir.as_os_str().is_empty()
    {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp = PathBuf::from(tmp);
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .and_then(|()| std::fs::rename(&tmp, path));
    if let Err(err) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(err.into());
    }
    Ok(())
}

/// The date and the rates in the ECB's daily file: its `<Cube time='…'>`
/// and each `<Cube currency='USD' rate='1.0812'/>`. `None` when it holds no
/// date or no rate.
fn parse_ecb(xml: &str) -> Option<(String, HashMap<String, String>)> {
    let attribute = |tag: &str, name: &str| -> Option<String> {
        let start = tag.find(&format!("{name}="))? + name.len() + 1;
        let quote = tag[start..].chars().next()?;
        let rest = &tag[start + quote.len_utf8()..];
        Some(rest[..rest.find(quote)?].to_owned())
    };
    let mut date = None;
    let mut rates = HashMap::new();
    for tag in xml.split('<').filter(|t| t.starts_with("Cube")) {
        if let Some(time) = attribute(tag, "time") {
            date = Some(time);
        }
        if let (Some(code), Some(rate)) = (attribute(tag, "currency"), attribute(tag, "rate"))
            && code.len() == 3
            && code.bytes().all(|b| b.is_ascii_uppercase())
            && positive(&rate).is_some()
        {
            rates.insert(code, rate);
        }
    }
    (!rates.is_empty()).then_some((date?, rates))
}

/// The euro prices in CoinGecko's `simple/price` answer, by ticker:
/// `{"bitcoin":{"eur":62110},"shiba-inu":{"eur":3.85e-06}}`. Only the coins
/// in [`COINS`] are read; `None` when none of them is there.
fn parse_coingecko(json: &str) -> Option<HashMap<String, String>> {
    let mut prices = HashMap::new();
    for (id, ticker) in COINS {
        let Some(at) = json.find(&format!("\"{id}\"")) else {
            continue;
        };
        let rest = &json[at + id.len() + 2..];
        let Some(eur) = rest.find("\"eur\"") else {
            continue;
        };
        // The price belongs to this coin only if no other object starts
        // between the id and the key.
        if rest[..eur].contains('}') {
            continue;
        }
        let number: String = rest[eur + 5..]
            .trim_start_matches([' ', ':'])
            .chars()
            .take_while(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '-' | '+'))
            .collect();
        if positive(&number).is_some() {
            prices.insert((*ticker).to_owned(), number);
        }
    }
    (!prices.is_empty()).then_some(prices)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The shape of the ECB's file, trimmed to three currencies.
    const ECB_SAMPLE: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<gesmes:Envelope xmlns:gesmes=\"http://www.gesmes.org/xml/2002-08-01\" xmlns=\"http://www.ecb.int/vocabulary/2002-08-01/eurofxref\">
\t<gesmes:subject>Reference rates</gesmes:subject>
\t<Cube>
\t\t<Cube time='2026-11-12'>
\t\t\t<Cube currency='USD' rate='1.0812'/>
\t\t\t<Cube currency='JPY' rate='165.43'/>
\t\t\t<Cube currency='GBP' rate='0.8350'/>
\t\t</Cube>
\t</Cube>
</gesmes:Envelope>";

    /// A CoinGecko answer as it came on 2026-11-13.
    const COINGECKO_SAMPLE: &str = r#"{"bitcoin":{"eur":62110},"ethereum":{"eur":1746.04},"shiba-inu":{"eur":3.85e-06},"tether":{"eur":0.903347}}"#;

    /// Rates from the samples, fetched at second 1000, for other modules'
    /// tests.
    pub fn sample_rates() -> Rates {
        let (date, per_euro) = parse_ecb(ECB_SAMPLE).unwrap();
        let fiat = Cache {
            fetched: Some(1_000),
            date: Some(date),
            per_euro,
            ..Cache::default()
        };
        let crypto = Cache {
            fetched: Some(1_000),
            euros: parse_coingecko(COINGECKO_SAMPLE).unwrap(),
            ..Cache::default()
        };
        Rates {
            fiat: fiat.table(),
            crypto: crypto.table(),
        }
    }

    #[test]
    fn the_ecb_file_parses() {
        let (date, rates) = parse_ecb(ECB_SAMPLE).unwrap();
        assert_eq!(date, "2026-11-12");
        assert_eq!(rates.len(), 3);
        assert_eq!(rates["USD"], "1.0812");
        assert_eq!(parse_ecb("<html>maintenance</html>"), None);
    }

    #[test]
    fn the_coingecko_answer_parses() {
        let prices = parse_coingecko(COINGECKO_SAMPLE).unwrap();
        assert_eq!(prices["BTC"], "62110");
        assert_eq!(prices["SHIB"], "3.85e-06");
        assert_eq!(prices.len(), 4);
        // A coin with no price of its own does not take the next one's.
        let partial = parse_coingecko(r#"{"bitcoin":{},"ethereum":{"eur":1746.04}}"#).unwrap();
        assert_eq!(partial.get("BTC"), None);
        assert_eq!(partial["ETH"], "1746.04");
        assert_eq!(parse_coingecko(r#"{"status":{"error_code":429}}"#), None);
    }

    #[test]
    fn currencies_by_code_symbol_and_case() {
        let rates = sample_rates();
        let usd = BigRational::new(10000.into(), 10812.into());
        assert_eq!(
            rates.currency("USD"),
            Some(("USD".into(), usd.clone(), Source::Ecb))
        );
        assert_eq!(
            rates.currency("usd"),
            Some(("USD".into(), usd, Source::Ecb))
        );
        let code = |name| rates.currency(name).map(|(code, _, _)| code);
        assert_eq!(code("$").as_deref(), Some("USD"));
        assert_eq!(code("€").as_deref(), Some("EUR"));
        assert_eq!(code("btc").as_deref(), Some("BTC"));
        assert_eq!(
            rates.currency("BTC").map(|(_, _, s)| s),
            Some(Source::CoinGecko)
        );
        assert_eq!(rates.currency("CHF"), None);
        assert_eq!(Rates::default().currency("USD"), None);
        assert!(Rates::default().currency("EUR").is_some());
    }

    #[test]
    fn the_note_names_each_source_used() {
        let rates = sample_rates();
        let at = UNIX_EPOCH + Duration::from_secs(1_000 + 3 * 60 * 60);
        assert_eq!(
            rates.note(&[Source::Ecb], at).as_deref(),
            Some("rates: ECB 2026-11-12")
        );
        assert_eq!(
            rates.note(&[Source::Ecb, Source::CoinGecko], at).as_deref(),
            Some("rates: ECB 2026-11-12, CoinGecko 3 h ago")
        );
        assert_eq!(rates.note(&[], at), None);
        assert_eq!(rough_age(Duration::from_secs(30)), "moments");
        assert_eq!(rough_age(Duration::from_secs(5 * 60)), "5 min");
        assert_eq!(rough_age(Duration::from_secs(3 * 86400)), "3 days");
    }

    #[test]
    fn bad_rates_are_dropped() {
        assert!(positive("1.0812").is_some());
        assert_eq!(
            positive("3.85e-06"),
            Some(BigRational::new(385.into(), 100_000_000.into()))
        );
        assert!(positive("0").is_none());
        assert!(positive("-1").is_none());
        assert!(positive("1e").is_none());
        assert!(positive("").is_none());
        assert!(positive("NaN").is_none());
    }

    #[test]
    fn the_cache_round_trips_and_goes_stale() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join(Source::Ecb.cache_name());
        let (date, per_euro) = parse_ecb(ECB_SAMPLE).unwrap();
        let cache = Cache {
            fetched: Some(1_000),
            date: Some(date),
            per_euro,
            ..Cache::default()
        };
        write_atomically(&path, &toml::to_string(&cache).unwrap()).unwrap();
        let read = read_cache(&path).unwrap();
        assert_eq!(read.per_euro, cache.per_euro);
        let at = |secs: u64| UNIX_EPOCH + Duration::from_secs(secs);
        assert!(!read.is_stale(ECB_MAX_AGE, at(1_000 + ECB_MAX_AGE.as_secs())));
        assert!(read.is_stale(ECB_MAX_AGE, at(1_001 + ECB_MAX_AGE.as_secs())));
    }

    #[test]
    fn concurrent_writes_never_expose_a_torn_cache_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(Source::Ecb.cache_name());
        let payloads: Vec<String> = (0..4u64)
            .map(|w| {
                let mut per_euro = HashMap::new();
                per_euro.insert("USD".to_owned(), format!("1.{w:04}"));
                let cache = Cache {
                    fetched: Some(1_000 + w),
                    date: Some(format!("2026-11-{:02}-{}", 10 + w, "x".repeat(64 * 1024))),
                    per_euro,
                    ..Cache::default()
                };
                toml::to_string(&cache).unwrap()
            })
            .collect();
        write_atomically(&path, &payloads[0]).unwrap();

        std::thread::scope(|s| {
            for payload in &payloads {
                let path = &path;
                s.spawn(move || {
                    for _ in 0..25 {
                        if cfg!(unix) {
                            write_atomically(path, payload).unwrap();
                        } else {
                            // Windows refuses the rename while a reader has the
                            // file open; that refresh is skipped, never torn.
                            let _ = write_atomically(path, payload);
                        }
                    }
                });
            }
            for _ in 0..4 {
                let path = &path;
                let payloads = &payloads;
                s.spawn(move || {
                    for _ in 0..100 {
                        let text = if cfg!(unix) {
                            std::fs::read_to_string(path).unwrap()
                        } else {
                            // A read can lose to a rename in progress on Windows;
                            // only a successful read is checked for completeness.
                            let Ok(text) = std::fs::read_to_string(path) else {
                                continue;
                            };
                            text
                        };
                        assert!(
                            payloads.contains(&text),
                            "reader saw unexpected cache contents (len {})",
                            text.len()
                        );
                        let cache: Cache =
                            toml::from_str(&text).expect("every complete cache file must parse");
                        let expected_rate = format!(
                            "1.{:04}",
                            cache.fetched.expect("test cache has fetched") - 1_000
                        );
                        assert_eq!(
                            cache.per_euro.get("USD").map(String::as_str),
                            Some(expected_rate.as_str())
                        );
                    }
                });
            }
        });

        let entries: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(entries, [Source::Ecb.cache_name()]);
    }

    #[test]
    fn write_atomically_leaves_no_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(Source::Ecb.cache_name());
        write_atomically(&path, "fetched = 1\n").unwrap();
        write_atomically(&path, "fetched = 2\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "fetched = 2\n");

        // A directory in the way makes the rename fail.
        let blocked = dir.path().join("blocked");
        std::fs::create_dir(&blocked).unwrap();
        write_atomically(&blocked, "fetched = 3\n").unwrap_err();

        let mut names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names, ["blocked", Source::Ecb.cache_name()]);
    }

    #[test]
    fn decimals_follow_the_currency() {
        assert_eq!(decimals("JPY"), 0);
        assert_eq!(decimals("USD"), 2);
        assert_eq!(decimals("BTC"), 8);
    }

    #[test]
    fn old_cache_with_empty_date_and_zero_fetched_loads_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let ecb_path = dir.path().join(Source::Ecb.cache_name());
        std::fs::write(
            &ecb_path,
            "fetched = 0\ndate = \"\"\n\n[per_euro]\nUSD = \"1.0812\"\n",
        )
        .unwrap();
        let ecb_cache = read_cache(&ecb_path).unwrap();
        assert_eq!(ecb_cache.fetched, None);
        assert_eq!(ecb_cache.date, None);
        assert!(ecb_cache.is_stale(ECB_MAX_AGE, UNIX_EPOCH + Duration::from_secs(10)));

        let cg_path = dir.path().join(Source::CoinGecko.cache_name());
        std::fs::write(
            &cg_path,
            "fetched = 1000\ndate = \"\"\n\n[euros]\nBTC = \"62110\"\n",
        )
        .unwrap();
        let cg_cache = read_cache(&cg_path).unwrap();
        assert_eq!(cg_cache.fetched, Some(1000));
        assert_eq!(cg_cache.date, None);

        let rates = Rates {
            fiat: ecb_cache.table(),
            crypto: cg_cache.table(),
        };
        assert!(rates.currency("USD").is_some());
        assert!(rates.currency("BTC").is_some());
        let at = UNIX_EPOCH + Duration::from_secs(1_000 + 3 * 60 * 60);
        assert_eq!(
            rates.note(&[Source::Ecb, Source::CoinGecko], at).as_deref(),
            Some("rates: CoinGecko 3 h ago")
        );
    }

    #[test]
    fn cache_without_date_omits_the_field_and_round_trips() {
        let mut euros = HashMap::new();
        euros.insert("BTC".to_owned(), "62110".to_owned());
        let cache = Cache {
            fetched: Some(1_000),
            date: None,
            euros,
            ..Cache::default()
        };
        let toml_text = toml::to_string(&cache).unwrap();
        assert!(!toml_text.contains("date"), "{toml_text}");
        let back: Cache = toml::from_str(&toml_text).unwrap();
        assert_eq!(back.fetched, Some(1_000));
        assert_eq!(back.date, None);
        assert_eq!(back.euros.get("BTC").map(String::as_str), Some("62110"));
    }
}
