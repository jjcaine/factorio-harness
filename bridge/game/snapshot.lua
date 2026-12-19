-- Runs inside the game via RCON. Prints one JSON object describing the world.
-- Keep this read-only: it must never change game state.
local s = game.surfaces.nauvis
local f = game.forces.player
local P = defines.flow_precision_index.one_minute

local function rates(stats)
  local produced, consumed = {}, {}
  for name, _ in pairs(stats.input_counts) do
    local v = stats.get_flow_count{name = name, category = "input", precision_index = P}
    if v > 0.01 then produced[name] = v end
  end
  for name, _ in pairs(stats.output_counts) do
    local v = stats.get_flow_count{name = name, category = "output", precision_index = P}
    if v > 0.01 then consumed[name] = v end
  end
  return produced, consumed
end

local items_made, items_used = rates(f.get_item_production_statistics(s))
local kills_by_us = {}
for name, n in pairs(f.get_kill_count_statistics(s).input_counts) do kills_by_us[name] = n end
local our_losses = {}
for name, n in pairs(f.get_kill_count_statistics(s).output_counts) do our_losses[name] = n end

-- Power: one entry per electric network, found via its poles.
local networks, seen = {}, {}
for _, pole in pairs(s.find_entities_filtered{type = "electric-pole", force = f}) do
  local id = pole.electric_network_id
  if id and not seen[id] then
    seen[id] = true
    local st = pole.electric_network_statistics
    local gen, use = 0, 0
    for name, _ in pairs(st.input_counts) do
      gen = gen + st.get_flow_count{name = name, category = "input", precision_index = defines.flow_precision_index.five_seconds}
    end
    for name, _ in pairs(st.output_counts) do
      use = use + st.get_flow_count{name = name, category = "output", precision_index = defines.flow_precision_index.five_seconds}
    end
    -- flow counts are joules per tick over the window; *60 = watts
    table.insert(networks, {id = id, produced_w = gen * 60, consumed_w = use * 60})
  end
end

-- Our buildings: compact list for the map ([name, x, y]).
local buildings, counts, damaged = {}, {}, {}
for _, e in pairs(s.find_entities_filtered{force = f}) do
  if e.type ~= "character" then
    counts[e.name] = (counts[e.name] or 0) + 1
    table.insert(buildings, {e.name, math.floor(e.position.x), math.floor(e.position.y)})
    if e.health and e.max_health and e.health < e.max_health then
      table.insert(damaged, {name = e.name, x = math.floor(e.position.x), y = math.floor(e.position.y), hp = e.health / e.max_health})
    end
  end
end

-- Turrets and their ammo: the first security signal.
local turrets = {}
for _, t in pairs(s.find_entities_filtered{type = {"ammo-turret"}, force = f}) do
  local inv = t.get_inventory(defines.inventory.turret_ammo)
  table.insert(turrets, {x = math.floor(t.position.x), y = math.floor(t.position.y), ammo = inv and inv.get_item_count() or 0})
end

local players = {}
for _, p in pairs(game.connected_players) do
  table.insert(players, {name = p.name, x = p.position.x, y = p.position.y, surface = p.surface.name})
end

local nests = {}
for _, e in pairs(s.find_entities_filtered{type = {"unit-spawner", "turret"}, force = "enemy"}) do
  table.insert(nests, {e.type == "unit-spawner" and "nest" or "worm", math.floor(e.position.x), math.floor(e.position.y)})
end

local research = nil
if f.current_research then
  research = {name = f.current_research.name, progress = f.research_progress}
end

rcon.print(helpers.table_to_json({
  tick = game.tick,
  players = players,
  items_made_per_min = items_made,
  items_used_per_min = items_used,
  power = networks,
  pollution = s.get_total_pollution(),
  evolution = game.forces.enemy.get_evolution_factor(s),
  research = research,
  building_counts = counts,
  buildings = buildings,
  damaged = damaged,
  turrets = turrets,
  nests = nests,
  kills = kills_by_us,
  losses = our_losses,
}))
