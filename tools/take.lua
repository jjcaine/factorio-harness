-- description: Your character moves items from a building within reach into its own inventory: plates out of a furnace, anything out of a chest. Get x and y from `look`; if it is out of reach, `walk_to` it first.
-- input: item string - what to take, such as iron-plate
-- input: count integer - the most to take, 1 or more
-- input: x number - a point on the building, such as its center
-- input: y number - a point on the building, such as its center; +y is south
-- returns: JSON {from, moved, now_in_inventory, still_holds: {item: count}}. moved can be less than count if the building has fewer or your inventory is full.
-- returns: still_holds is everything in the building after. Fails if nothing moved, and says what the building holds.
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
local available, room = target.get_item_count(args.item), inventory.get_insertable_count(args.item)
if available == 0 then
  error("the " .. target.name .. " has no " .. args.item .. ". It holds: " .. helpers.table_to_json(holds()), 0)
end
if room == 0 then error("your inventory has no room for " .. args.item, 0) end
local removed = target.remove_item{name = args.item, count = math.min(args.count, available, room)}
local moved = removed > 0 and inventory.insert{name = args.item, count = removed} or 0
if moved < removed then target.insert{name = args.item, count = removed - moved} end -- give back what didn't fit
if moved == 0 then error("nothing moved: the " .. target.name .. " holds " .. available .. " " .. args.item .. " but gave none", 0) end
rcon.print(helpers.table_to_json{
  from = target.name, moved = moved, now_in_inventory = inventory.get_item_count(args.item), still_holds = holds()
})
