use std::sync::Arc;

use anyhow::Result;
use hum_nest::{serve_nurse, NurseAdvert};

use crate::keeper::Keeper;
use crate::{HIVE, SOURCE, VERSION};

pub async fn keep(label: &str, flowers: Vec<String>) -> Result<()> {
    let hive_of = |bid: &str| hum_identity::entry(bid).filter(|e| !e.exited).map(|e| e.hive);
    let keeper = Arc::new(Keeper::new(HIVE, flowers.clone(), Arc::new(hive_of)));
    let advert = NurseAdvert {
        hive: HIVE.to_string(),
        label: label.to_string(),
        version: VERSION.to_string(),
        models: flowers,
        source: Some(SOURCE.to_string()),
    };
    serve_nurse(keeper, advert).await
}
