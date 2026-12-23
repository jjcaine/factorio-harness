//! The built-in game tools. Read-only: `evolution`, `position`. Actions: `say` (asks first),
//! `mark` and `unmark` (no approval, because a tag can be undone).
use crate::audit::audit;
use crate::rcon::{lua_escape, rcon, run_lua};

/// Planet names go inside Lua, so only allow plain names. Without this check the model could pass
/// something like `nauvis') game.player.die() --` and run its own Lua.
fn check_planet(planet: &str) -> std::io::Result<()> {
    if planet.is_empty() || !planet.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(std::io::Error::other(format!("not a valid planet name: {planet:?}")));
    }
    Ok(())
}

// ---------- Read-only tools ----------

#[nanocode::tool(
    description = "Read the enemy evolution factor (0 to 1) on a planet. Higher means stronger biters. Planet names are lowercase, e.g. nauvis."
)]
pub async fn evolution(planet: String) -> std::io::Result<f64> {
    check_planet(&planet)?;
    let lua = format!("rcon.print(game.forces.enemy.get_evolution_factor('{planet}'))");
    let reply = run_lua(&lua).map_err(std::io::Error::other)?;
    reply
        .trim()
        .parse::<f64>()
        .map_err(|_| std::io::Error::other(format!("expected a number, the game said: {reply}")))
}

#[nanocode::tool(
    description = "Where each online player's character is standing right now: name, planet, x, y. +x is east, +y is south. Call it again whenever you need a position; players move."
)]
pub async fn position() -> std::io::Result<String> {
    // `physical_position` is the character's body, even while the player looks at the map elsewhere.
    let lua = "local out = {} \
        for _, p in pairs(game.connected_players) do \
            table.insert(out, {name = p.name, planet = p.physical_surface.name, \
                x = math.floor(p.physical_position.x), y = math.floor(p.physical_position.y)}) \
        end \
        rcon.print(helpers.table_to_json(out))";
    let reply = run_lua(lua).map_err(std::io::Error::other)?;
    // Factorio writes an empty list as `{}`.
    if reply == "{}" || reply == "[]" {
        return Ok("nobody is online".to_string());
    }
    Ok(reply)
}

// ---------- The first action: say (design in devlog/2026-12-20.md) ----------

#[nanocode::tool(
    description = "Post a short message (max 200 characters) to the in-game chat, shown as `[agent] <message>`. John must approve every call in his terminal; it can't be undone. If John declines, don't retry or rephrase: tell him and ask what he wants."
)]
pub async fn say(message: String) -> std::io::Result<String> {
    if message.trim().is_empty() || message.chars().count() > 200 {
        return Err(std::io::Error::other("message must be 1 to 200 characters"));
    }

    // The gate (for now inside the tool): show exactly what will happen, then wait for John.
    eprintln!("\x1b[35m━━ ACTION PROPOSED ━━\x1b[0m");
    eprintln!("say: post to game chat: [agent] {message}");
    eprintln!("this can't be undone.");
    eprint!("approve? y = yes, anything else = no (you can add a reason, e.g. \"n too chatty\"): ");
    let answer = nanocode::platform::spawn_blocking(|| {
        let mut s = String::new();
        std::io::stdin().read_line(&mut s).map(|_| s)
    })
    .await??;
    let answer = answer.trim().to_string();
    let approved = answer == "y" || answer == "yes";

    let result = if approved {
        let lua = format!("/sc game.print(\"[agent] \" .. \"{}\") rcon.print(\"ok\")", lua_escape(&message));
        match rcon(&lua) {
            Ok(reply) if reply.trim() == "ok" => Ok("posted to game chat".to_string()),
            Ok(reply) => Err(format!("the game said: {reply}")),
            Err(e) => Err(e.to_string()),
        }
    } else {
        // Everything after the first word is the reason ("n too chatty" -> "too chatty").
        let reason = answer.split_once(' ').map(|(_, r)| r.trim()).unwrap_or("no reason given");
        Err(format!("declined by John: {reason}"))
    };

    audit("say", &serde_json::json!({ "message": message }), Some(approved), &answer, &result);
    result.map_err(std::io::Error::other)
}

// ---------- Actions that can be undone: mark and unmark (no approval) ----------

#[nanocode::tool(
    description = "Place a tag on the map, shown as `[agent] <text>` (text max 100 characters). Returns the tag's id; `unmark` needs it to remove the tag. For a player's own location, call `position` first."
)]
pub async fn mark(planet: String, x: f64, y: f64, text: String) -> std::io::Result<String> {
    check_planet(&planet)?;
    if text.trim().is_empty() || text.chars().count() > 100 {
        return Err(std::io::Error::other("text must be 1 to 100 characters"));
    }
    // Factorio happily tags unexplored map, so check first. Maps are explored in 32x32 chunks.
    let lua = format!(
        "local s = game.surfaces['{planet}'] \
        if not s then rcon.print('no such planet in this game') return end \
        if not game.forces.player.is_chunk_charted(s, {{math.floor({x} / 32), math.floor({y} / 32)}}) then \
            rcon.print('that part of the map is unexplored') return end \
        local tag = game.forces.player.add_chart_tag(s, {{position = {{{x}, {y}}}, text = \"[agent] {}\"}}) \
        rcon.print(tag and ('id ' .. tag.tag_number) or 'the game refused to place a tag there')",
        lua_escape(&text)
    );
    let result = match run_lua(&lua) {
        Ok(reply) if reply.starts_with("id ") => Ok(format!("tag placed, {reply}")),
        Ok(reply) => Err(reply),
        Err(e) => Err(e),
    };
    let input = serde_json::json!({ "planet": planet, "x": x, "y": y, "text": text });
    audit("mark", &input, None, "", &result);
    result.map_err(std::io::Error::other)
}

#[nanocode::tool(
    description = "Remove a map tag that `mark` placed, by its id. Refuses tags that don't start with `[agent]`: those belong to a human."
)]
pub async fn unmark(id: u32) -> std::io::Result<String> {
    // Look through every planet for the tag. string.sub(text, 1, 7) is its first 7 characters.
    let lua = format!(
        "for _, s in pairs(game.surfaces) do \
            for _, tag in pairs(game.forces.player.find_chart_tags(s)) do \
                if tag.tag_number == {id} then \
                    if string.sub(tag.text, 1, 7) ~= '[agent]' then rcon.print('refused: a human placed that tag') return end \
                    tag.destroy() rcon.print('ok') return \
                end \
            end \
        end \
        rcon.print('no tag with that id; someone may have removed it already')"
    );
    let result = match run_lua(&lua) {
        Ok(reply) if reply == "ok" => Ok(format!("tag {id} removed")),
        Ok(reply) => Err(reply),
        Err(e) => Err(e),
    };
    audit("unmark", &serde_json::json!({ "id": id }), None, "", &result);
    result.map_err(std::io::Error::other)
}
