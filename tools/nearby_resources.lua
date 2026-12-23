-- description: Finds nearby resource patches and ranks them by distance from the player
-- input: planet string
-- input: limit integer optional
-- access: read
local player = nil
for _, candidate in pairs(game.connected_players) do
  if candidate.surface.name == args.planet then
    player = candidate
    break
  end
end
if not player then error("No connected player on planet " .. args.planet, 0) end

local pos = player.position
local resources = player.surface.find_entities_filtered{
  type = "resource",
  position = pos,
  radius = 80
}
local groups = {}
for _, entity in pairs(resources) do
  local name = entity.name
  local group = groups[name]
  if not group then
    group = {resource = name, tiles = 0, amount = 0, closest_distance = nil, x = nil, y = nil}
    groups[name] = group
  end
  group.tiles = group.tiles + 1
  group.amount = group.amount + entity.amount
  local dx = entity.position.x - pos.x
  local dy = entity.position.y - pos.y
  local distance = math.sqrt(dx * dx + dy * dy)
  if not group.closest_distance or distance < group.closest_distance then
    group.closest_distance = distance
    group.x = math.floor(entity.position.x + 0.5)
    group.y = math.floor(entity.position.y + 0.5)
  end
end

local ranked = {}
for _, group in pairs(groups) do ranked[#ranked + 1] = group end
table.sort(ranked, function(a, b)
  if a.closest_distance == b.closest_distance then return a.resource < b.resource end
  return a.closest_distance < b.closest_distance
end)
local limit = args.limit or 8
local result = {}
for i = 1, math.min(limit, #ranked) do
  result[#result + 1] = ranked[i]
end
rcon.print(helpers.table_to_json(result))
