//! Open-Meteo: no key, no account. Off until a town is picked in settings.
use crate::net;
use crate::settings::Place;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Weather { pub temp: i32, pub icon: &'static str, pub days: Vec<(String, &'static str, i32, i32)> }

pub fn icon(code: i64, day: bool) -> &'static str {
    match code { 0 | 1 => if day { "sun" } else { "moon" }, 71..=77 | 85 | 86 => "snow", 51..=67 | 80..=82 | 95..=99 => "rain", _ => "cloud" }
}

pub fn fetch(p: &Place, fahrenheit: bool) -> Result<(Weather, String), String> {
    let base = net::base("THINGREVIVED_METEO", "https://api.open-meteo.com");
    let unit = if fahrenheit { "fahrenheit" } else { "celsius" };
    // two decimals is about a kilometre: enough for weather, not an address
    let v = net::get_json(&format!("{base}/v1/forecast?latitude={:.2}&longitude={:.2}&current=temperature_2m,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min&forecast_days=4&timezone=auto&temperature_unit={unit}", p.lat, p.lon))?;
    let c = &v["current"];
    let d = &v["daily"];
    let days = (1..4).filter_map(|i| {
        let date: jiff::civil::Date = d["time"][i].as_str()?.parse().ok()?;
        Some((date.strftime("%a").to_string(), icon(d["weather_code"][i].as_i64()?, true), d["temperature_2m_max"][i].as_f64()?.round() as i32, d["temperature_2m_min"][i].as_f64()?.round() as i32))
    }).collect();
    Ok((Weather { temp: c["temperature_2m"].as_f64().ok_or("no temperature")?.round() as i32, icon: icon(c["weather_code"].as_i64().unwrap_or(3), c["is_day"].as_i64() != Some(0)), days }, v["timezone"].as_str().unwrap_or("").into()))
}

pub fn find(name: &str) -> Result<Vec<Place>, String> {
    let base = net::base("THINGREVIVED_GEO", "https://geocoding-api.open-meteo.com");
    let v = net::get_json(&format!("{base}/v1/search?count=8&name={}", net::encode(name)))?;
    Ok(v["results"].as_array().into_iter().flatten().filter_map(|r| {
        let region = r["admin1"].as_str().or(r["country"].as_str()).unwrap_or("");
        Some(Place { name: format!("{}, {region}", r["name"].as_str()?), lat: r["latitude"].as_f64()?, lon: r["longitude"].as_f64()? })
    }).collect())
}
