-- The game state sent to the model with every message. Runs inside the game and only reads.
-- Keep it short: add a line only when the model gets something wrong without it.
local lines = {}
local function add(text) lines[#lines + 1] = text end
local function round(number) return string.format("%.1f", number) end

-- "iron-ore 41, coal 7, ... and 3 more kinds", biggest first.
local function list(counts, most)
  local names = {}
  for name in pairs(counts) do names[#names + 1] = name end
  table.sort(names, function(a, b)
    if counts[a] == counts[b] then return a < b end
    return counts[a] > counts[b]
  end)
  local parts = {}
  for i = 1, math.min(#names, most) do parts[i] = names[i] .. " " .. counts[names[i]] end
  if #names > most then parts[#parts + 1] = "and " .. (#names - most) .. " more kinds" end
  if #parts == 0 then return "nothing" end
  return table.concat(parts, ", ")
end

-- "12.3 tiles north-east". +y is south.
local function where(from, to)
  local dx, dy = to.x - from.x, to.y - from.y
  local names = {"east", "south-east", "south", "south-west", "west", "north-west", "north", "north-east"}
  local eighth = math.floor(math.atan2(dy, dx) / (math.pi / 4) + 0.5) % 8
  return round(math.sqrt(dx * dx + dy * dy)) .. " tiles " .. names[eighth + 1]
end

add("tick " .. game.tick .. " (60 ticks = 1 second)")
if #game.connected_players == 0 then add("no players online") end

local forces = {} -- research belongs to a team, so list each team once
for _, player in pairs(game.connected_players) do
  local force, surface, position = player.force, player.physical_surface, player.physical_position
  forces[force.name] = force
  add("player " .. player.name .. ": on " .. surface.name .. " at x " .. round(position.x) .. ", y " .. round(position.y))
  if player.physical_vehicle then add("  in vehicle: " .. player.physical_vehicle.name) end

  local character = player.character
  if not character then
    add("  no character (dead, or not in a normal body)")
  else
    add("  health: " .. math.floor(character.health) .. " of " .. math.floor(character.max_health) .. (character.in_combat and ", in combat" or ""))

    local inventory, items = character.get_main_inventory(), {}
    for _, item in pairs(inventory.get_contents()) do
      local name = item.quality == "normal" and item.name or item.name .. " (" .. item.quality .. ")"
      items[name] = item.count
    end
    add("  inventory: " .. list(items, 20) .. "; empty slots: " .. inventory.count_empty_stacks())

    -- Hand-mining reaches less far than building or opening a machine.
    local ore = {}
    for _, tile in pairs(surface.find_entities_filtered{type = "resource", position = position, radius = character.resource_reach_distance}) do
      ore[tile.name] = (ore[tile.name] or 0) + tile.amount
    end
    add("  resources left in the ground within mining reach (" .. round(character.resource_reach_distance) .. " tiles): " .. list(ore, 5))

    local built = {}
    for _, entity in pairs(surface.find_entities_filtered{force = force, position = position, radius = character.reach_distance}) do
      if entity.type ~= "character" then built[entity.name] = (built[entity.name] or 0) + 1 end
    end
    add("  buildings within reach (" .. round(character.reach_distance) .. " tiles): " .. list(built, 10))
  end

  local enemy = surface.find_nearest_enemy{position = position, max_distance = 100, force = force}
  add("  nearest enemy: " .. (enemy and enemy.name .. ", " .. where(position, enemy.position) or "none within 100 tiles"))

  for _, kind in pairs({"entity_under_attack", "entity_destroyed"}) do
    for index, by_type in pairs(player.get_alerts{type = defines.alert_type[kind]}) do
      local count = 0
      for _, alerts in pairs(by_type) do count = count + #alerts end
      if count > 0 then add("  alert on " .. game.surfaces[index].name .. ": " .. kind .. " x" .. count) end
    end
  end
end

for name, force in pairs(forces) do
  local research = force.current_research
  add("research (team " .. name .. "): " .. (research and research.name .. ", " .. math.floor(force.research_progress * 100) .. "% done" or "none"))
end
rcon.print(table.concat(lines, "\n"))
