//! `api_docs`: the agent's lookup into the official Factorio Lua API docs (data/docs/, gitignored).
use crate::setup::{data_dir, shorten};

#[nanocode::tool(
    description = "Look up the official Factorio 2.1 runtime Lua API. Use it before writing any Lua; don't trust your memory. Query forms: a class (`LuaEntity`) lists its members; a member (`LuaEntity.status`) gives full details; `defines.entity_status` lists values; a type or event name (`MapPosition`) shows it; anything else is a keyword search (`production statistics`)."
)]
pub async fn api_docs(query: String) -> std::io::Result<String> {
    let path = format!("{}/docs/runtime-api.json", data_dir());
    let text = std::fs::read_to_string(&path).map_err(|_| {
        std::io::Error::other(format!(
            "API docs missing. A human should run: curl --create-dirs -o {path} https://lua-api.factorio.com/2.1.28/runtime-api.json"
        ))
    })?;
    let docs: serde_json::Value = serde_json::from_str(&text)?;
    Ok(shorten(&search_docs(&docs, query.trim())))
}

/// The list stored under `key`, or an empty one if there is none.
fn list<'a>(value: &'a serde_json::Value, key: &str) -> &'a [serde_json::Value] {
    value[key].as_array().map(|v| v.as_slice()).unwrap_or(&[])
}

/// The item called `name` in the list stored under `key`.
fn named<'a>(value: &'a serde_json::Value, key: &str, name: &str) -> Option<&'a serde_json::Value> {
    list(value, key).iter().find(|item| item["name"] == name)
}

fn search_docs(docs: &serde_json::Value, query: &str) -> String {
    let names = |value: &serde_json::Value, key: &str| -> String {
        list(value, key).iter().filter_map(|i| i["name"].as_str()).collect::<Vec<_>>().join(", ")
    };

    // defines.entity_status, or deeper: defines.control_behavior.inserter
    if let Some(rest) = query.strip_prefix("defines.") {
        let mut parts = rest.split('.');
        let mut found = named(docs, "defines", parts.next().unwrap_or(""));
        for part in parts {
            found = found.and_then(|d| named(d, "subkeys", part).or_else(|| named(d, "values", part)));
        }
        if let Some(d) = found {
            return format!("{query}: {}\nvalues: {}\nsubkeys: {}", d["description"], names(d, "values"), names(d, "subkeys"));
        }
    }

    // LuaEntity or LuaEntity.status. Members can be inherited, so walk up through the parents.
    let (class_name, member) = query.split_once(['.', ':']).unwrap_or((query, ""));
    let mut class = named(docs, "classes", class_name);
    if let (Some(c), "") = (class, member) {
        return format!(
            "{class_name}: {}\nparent (its members work here too): {}\nattributes: {}\nmethods: {}",
            c["description"], c["parent"], names(c, "attributes"), names(c, "methods")
        );
    }
    while let Some(c) = class {
        if let Some(m) = named(c, "attributes", member).or_else(|| named(c, "methods", member)) {
            return format!("{}.{member}:\n{m:#}", c["name"].as_str().unwrap_or(""));
        }
        class = c["parent"].as_str().and_then(|parent| named(docs, "classes", parent));
    }

    for key in ["concepts", "events", "global_objects", "global_functions"] {
        if let Some(item) = named(docs, key, query) {
            return format!("{key}: {item:#}");
        }
    }

    // Keyword search: every word must appear in the name or description. Name matches come first.
    let words: Vec<String> = query.to_lowercase().split_whitespace().map(String::from).collect();
    let mut hits: Vec<(usize, String)> = Vec::new();
    let mut consider = |name: String, item: &serde_json::Value| {
        let description = item["description"].as_str().unwrap_or("");
        let name_lower = name.to_lowercase();
        let all = format!("{name_lower} {}", description.to_lowercase());
        if words.iter().all(|w| all.contains(w.as_str())) {
            let missing_from_name = words.iter().filter(|w| !name_lower.contains(w.as_str())).count();
            hits.push((missing_from_name, format!("{name}: {}", description.lines().next().unwrap_or(""))));
        }
    };
    for class in list(docs, "classes") {
        let class_name = class["name"].as_str().unwrap_or("");
        consider(class_name.to_string(), class);
        for m in list(class, "attributes").iter().chain(list(class, "methods")) {
            consider(format!("{class_name}.{}", m["name"].as_str().unwrap_or("")), m);
        }
    }
    for (key, prefix) in [("defines", "defines."), ("concepts", ""), ("events", "")] {
        for item in list(docs, key) {
            consider(format!("{prefix}{}", item["name"].as_str().unwrap_or("")), item);
        }
    }
    if hits.is_empty() {
        return format!("nothing found for {query:?}; try fewer or different words");
    }
    hits.sort_by_key(|(missing, _)| *missing); // keeps the docs' order between equals
    let total = hits.len();
    let lines: Vec<String> = hits.into_iter().take(30).map(|(_, line)| line).collect();
    format!("{total} matches, best {}:\n{}", lines.len(), lines.join("\n"))
}
