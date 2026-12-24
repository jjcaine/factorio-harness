-- description: Your character moves items from its inventory into a building within reach: fuel or ore into a furnace, ingredients into an assembler, anything into a chest. The game picks the right slot. Get x and y from `look`; if it is out of reach, `walk_to` it first.
-- input: item string - what to put in, such as coal
-- input: count integer - how many, 1 or more
-- input: x number - a point on the building, such as its center
-- input: y number - a point on the building, such as its center; +y is south
-- returns: JSON {into, moved, left_in_inventory, now_holds: {item: count}}. moved can be less than count if the building is full or you have fewer.
-- returns: now_holds is everything in the building after. Fails if nothing moved.
-- access: act
local me = storage.agent_body
if not (me and me.valid) then error("you have no body; call spawn_body first", 0) end
if not prototypes.item[args.item] then error("the game has no item called " .. args.item, 0) end
if args.count < 1 then error("count must be 1 or more, got " .. args.count, 0) end

local target
for _, entity in pairs(me.surface.find_entities_filtered{position = {args.x, args.y}, force = me.force}) do
  if entity.type ~= "character" and entity.get_max_inventory_index() > 0 then target = entity break end
end
if not target then error(string.format("no building of your team that holds items at x %.1f, y %.1f; call look to see where they are", args.x, args.y), 0) end
if not me.can_reach_entity(target) then
  local dx, dy = target.position.x - me.position.x, target.position.y - me.position.y
  error(string.format("the %s is %.1f tiles away and you can reach %d; walk_to it first", target.name, math.sqrt(dx * dx + dy * dy), me.reach_distance), 0)
end

local function holds()
  local counts = {}
  for i = 1, target.get_max_inventory_index() do
    local inventory = target.get_inventory(i)
    for _, item in pairs(inventory and inventory.get_contents() or {}) do
      local name = item.quality == "normal" and item.name or item.name .. " (" .. item.quality .. ")"
      counts[name] = target.get_item_count{name = item.name, quality = item.quality}
    end
  end
  return counts
end

local inventory = me.get_main_inventory()
local carrying = inventory.get_item_count(args.item)
if carrying == 0 then error("you are carrying no " .. args.item, 0) end
local moved = target.insert{name = args.item, count = math.min(args.count, carrying)}
if moved == 0 then
  error("the " .. target.name .. " took no " .. args.item .. ". It holds: " .. helpers.table_to_json(holds()), 0)
end
inventory.remove{name = args.item, count = moved}
rcon.print(helpers.table_to_json{
  into = target.name, moved = moved, left_in_inventory = inventory.get_item_count(args.item), now_holds = holds()
})
