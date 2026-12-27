use cheese_pointer::pet::Settings;
use cheese_pointer::render::Coat;

#[derive(Debug, Default)]
pub struct Config {
    pub settings: Settings,
    pub coat: Coat,
}
