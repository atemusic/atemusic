//! View-model puro de la ficha de un programa: texto de cada fila de episodio.
use podcasts::model::{Episode, Progress};

use crate::tr::{tr_args, Arg};
use i18n::{tr_in, Lang};

#[derive(Debug, Clone, PartialEq)]
pub struct EpisodeRow {
    pub date: String,
    pub title: String,
    pub right: String,
    pub dimmed: bool,
}


/// (año, mes, día) civil a partir de un instante Unix desplazado `offset_secs` (algoritmo de Hinnant).
fn civil(unix: i64, offset_secs: i64) -> (i32, u32, u32) {
    let z = (unix + offset_secs).div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = (yoe + era * 400) as i32 + (m <= 2) as i32;
    (y, m, d)
}

/// «27 nov» / «27 nov 2023» (en inglés «Nov 27» / «Nov 27, 2023»); sin año si es el actual.
pub fn date_text(lang: Lang, (y, m, d): (i32, u32, u32), current_year: i32) -> String {
    let month = tr_in(lang, &format!("month-short-{m}"), &[]);
    let day = d.to_string();
    if y == current_year {
        tr_in(lang, "date-day-month", &[("day", Arg::Str(&day)), ("month", Arg::Str(&month))])
    } else {
        let year = y.to_string();
        tr_in(lang, "date-day-month-year", &[("day", Arg::Str(&day)), ("month", Arg::Str(&month)), ("year", Arg::Str(&year))])
    }
}

fn duration_text(secs: u64) -> String {
    if secs >= 3600 {
        tr_args("podcast-duration-hm", &[("h", Arg::Num((secs / 3600) as i64)), ("m", Arg::Str(&format!("{:02}", secs % 3600 / 60)))])
    } else {
        tr_args("podcast-duration-m", &[("m", Arg::Num((secs / 60) as i64))])
    }
}

/// Como [`episode_row`], con la fecha de publicación en la zona horaria `utc_offset_secs`.
pub fn episode_row_at(ep: &Episode, p: &Progress, today: (i32, u32, u32), utc_offset_secs: i64) -> EpisodeRow {
    let date = if ep.published_at == 0 {
        String::new()
    } else {
        let (y, m, d) = civil(ep.published_at, utc_offset_secs);
        date_text(i18n::current(), (y, m, d), today.0)
    };
    let right = match ep.duration {
        Some(dur) if !p.played && !p.position.is_zero() => {
            let left = dur.saturating_sub(p.position).as_secs_f64();
            tr_args("podcast-minutes-left", &[("m", Arg::Num(((left / 60.0).ceil() as u64).max(1) as i64))])
        }
        Some(dur) => duration_text(dur.as_secs()),
        None => String::new(),
    };
    EpisodeRow { date, title: ep.title.clone(), right, dimmed: p.played }
}

/// Fila de un episodio con la fecha en UTC (determinista; la vista usa [`episode_row_at`]).
pub fn episode_row(ep: &Episode, p: &Progress, today: (i32, u32, u32)) -> EpisodeRow {
    episode_row_at(ep, p, today, 0)
}

/// Orden al pulsar un episodio: la cola es solo ese episodio, retomando donde se quedó.
pub fn play_episode_command(episode_id: &str, p: &Progress) -> player::engine::Command {
    player::engine::Command::LoadAt {
        queue: vec![podcasts::model::track_id(episode_id)],
        start: 0,
        position: podcasts::rules::resume_position(p),
    }
}
