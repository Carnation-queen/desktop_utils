pub mod log_window;
pub mod main_window;
pub mod novel_window;

pub fn weekday_label(date: chrono::NaiveDate, zh: bool) -> String {
    if zh {
        crate::service::holiday::weekday_cn(date).to_string()
    } else {
        crate::service::holiday::weekday_en(date).to_string()
    }
}
