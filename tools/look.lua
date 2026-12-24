-- description: Shows what is around your own character right now: buildings within reach with their coordinates and contents, and what you can mine. For things further away use `find`. Use it to get the x and y for put and take, and to check whether a furnace has fuel. The game state in the chat is from before your turn started, so call this after spawning or whenever things have changed.
-- returns: JSON {position: {x, y}, health, inventory: {item: count}, empty_slots, mineable: [{name, left, distance}], buildings: [{name, x, y, distance, status?, holds?: {item: count}}], buildings_not_shown}.
-- returns: x and y are centers, in tiles; +y is south. Lists are sorted nearest first; distance is rounded to half a tile. buildings has at most 20, only your team's, and only those within your reach (10 tiles).
-- returns: mineable is what `mine` can get from where you stand: left is ore units, or a number of trees or rocks. status is the game's own word, such as working, no_fuel or no_ingredients. holds is missing if the building is empty.
-- access: read
local me = storage.agent_body
if not (me and me.valid) then error("you have no body; call spawn_body first", 0) end

local function distance(entity)
  local dx, dy = entity.position.x - me.position.x, entity.position.y - me.position.y
  return math.floor(math.sqrt(dx * dx + dy * dy) * 2 + 0.5) / 2 -- halves; 8.2 would print as 8.199999999...
end
local function nearest_first(a, b) return a.distance < b.distance end

-- Adds an inventory's items to `counts`. Better-quality items are listed separately.
local function add_items(counts, inventory)
  for _, item in pairs(inventory and inventory.get_contents() or {}) do
    local name = item.quality == "normal" and item.name or item.name .. " (" .. item.quality .. ")"
    counts[name] = (counts[name] or 0) + item.count
  end
end

-- entity.status is a number, so look up its name.
local status_names = {}
for name, number in pairs(defines.entity_status) do status_names[number] = name end

local buildings = {}
for _, entity in pairs(me.surface.find_entities_filtered{force = me.force, position = me.position, radius = me.reach_distance}) do
  if entity.type ~= "character" then
    local holds = {}
    for i = 1, entity.get_max_inventory_index() do add_items(holds, entity.get_inventory(i)) end
    buildings[#buildings + 1] = {
      name = entity.name, x = entity.position.x, y = entity.position.y, distance = distance(entity),
      status = status_names[entity.status], holds = next(holds) and holds or nil
    }
  end
end
table.sort(buildings, nearest_first)
local not_shown = math.max(0, #buildings - 20)
for i = #buildings, 21, -1 do buildings[i] = nil end

-- One line per kind of ore or rock; all trees count as "tree", the name `mine` uses.
local kinds, mineable = {}, {}
local function add_mineable(entity, name, amount)
  if not kinds[name] then
    kinds[name] = {name = name, left = 0, distance = distance(entity)}
    mineable[#mineable + 1] = kinds[name]
  end
  kinds[name].left = kinds[name].left + amount
  kinds[name].distance = math.min(kinds[name].distance, distance(entity))
end
for _, ore in pairs(me.surface.find_entities_filtered{type = "resource", position = me.position, radius = me.resource_reach_distance}) do
  add_mineable(ore, ore.name, ore.amount)
end
for _, thing in pairs(me.surface.find_entities_filtered{type = {"tree", "simple-entity"}, force = "neutral", position = me.position, radius = me.reach_distance}) do
  add_mineable(thing, thing.type == "tree" and "tree" or thing.name, 1)
end
table.sort(mineable, nearest_first)

local carrying = {}
add_items(carrying, me.get_main_inventory())
rcon.print(helpers.table_to_json{
  position = {x = me.position.x, y = me.position.y}, health = me.health, inventory = carrying,
  empty_slots = me.get_main_inventory().count_empty_stacks(), mineable = mineable,
  buildings = buildings, buildings_not_shown = not_shown
})
