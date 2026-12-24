-- description: Finds the nearest things with this name around your own character, also far beyond your reach: your team's buildings, ore, trees or rocks. Use it to get coordinates for `walk_to`, `put` or `take`. For an overview of all ore patches use `nearby_resources`.
-- input: name string - exact game name, such as iron-chest, stone-furnace, iron-ore or big-rock; "tree" means any tree
-- input: limit integer optional - the most to return, 1 to 20 (default 5)
-- returns: JSON {name, total, ore_left?, nearest: [{x, y, distance, in_reach}]}. x and y are centers, in tiles; +y is south. Sorted nearest first; distance is rounded to half a tile.
-- returns: It searches 250 tiles around you, only where your team has explored. total is how many there are (for ore, the number of tiles, and ore_left is the units in them). total 0 means none.
-- returns: in_reach means you can use it from where you stand. If false, walk there first.
-- access: read
local me = storage.agent_body
if not (me and me.valid) then error("you have no body; call spawn_body first", 0) end
local limit = args.limit or 5
if limit < 1 or limit > 20 then error("limit must be 1 to 20, got " .. limit, 0) end

local filter = {position = me.position, radius = 250, force = {me.force, "neutral"}}
if args.name == "tree" then
  filter.type = "tree"
elseif prototypes.entity[args.name] then
  filter.name = args.name
else
  -- Not a real name. Suggest things you can build or mine whose name contains it.
  local similar = {}
  for name, prototype in pairs(prototypes.entity) do
    if #similar < 10 and not prototype.hidden and prototype.mineable_properties.minable and name:find(args.name, 1, true) then similar[#similar + 1] = name end
  end
  error("the game has nothing called " .. args.name .. (#similar > 0 and "; similar names: " .. table.concat(similar, ", ") or ""), 0)
end

local found, ore_left = {}, nil
for _, entity in pairs(me.surface.find_entities_filtered(filter)) do
  local x, y = entity.position.x, entity.position.y
  if entity ~= me and me.force.is_chunk_charted(me.surface, {math.floor(x / 32), math.floor(y / 32)}) then
    local dx, dy = x - me.position.x, y - me.position.y
    local distance = math.sqrt(dx * dx + dy * dy)
    local is_ore = entity.type == "resource"
    if is_ore then ore_left = (ore_left or 0) + entity.amount end
    found[#found + 1] = {
      x = x, y = y, distance = distance,
      in_reach = distance <= (is_ore and me.resource_reach_distance or me.reach_distance)
    }
  end
end
table.sort(found, function(a, b) return a.distance < b.distance end)
local nearest = {}
for i = 1, math.min(limit, #found) do
  nearest[i] = found[i]
  nearest[i].distance = math.floor(found[i].distance * 2 + 0.5) / 2
end
rcon.print(helpers.table_to_json{name = args.name, total = #found, ore_left = ore_left, nearest = nearest})
