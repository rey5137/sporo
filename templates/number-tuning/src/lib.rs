use sporo_body_sdk::{Gene, Guest, Item, rule};

struct Numbers;

impl Guest for Numbers {
    fn tune(mut baseline: Vec<Item>, genes: Vec<Gene>) -> Result<Vec<Item>, String> {
        // Host sends items and genes in byte order.
        for gene in genes {
            let (table, id, name) = gene.address().ok_or("invalid path")?;
            let field = baseline
                .iter_mut()
                .find(|item| item.table == table && item.id == id)
                .and_then(|item| item.fields.iter_mut().find(|field| field.name == name))
                .ok_or("missing field")?;
            rule(&gene.path);
            field.setting = gene.setting;
        }
        Ok(baseline)
    }
}

sporo_body_sdk::export!(Numbers with_types_in sporo_body_sdk::bindings);
