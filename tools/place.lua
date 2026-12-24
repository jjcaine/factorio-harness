-- description: Your character places one building from its inventory on the ground. It must be within your building reach, and the spot must be free.
-- input: item string - the item to place, such as stone-furnace; you must be carrying it
-- input: x number - where the center of the building goes, in tiles
-- input: y number - where the center of the building goes, in tiles; +y is south
-- input: direction string optional - north, east, south or west (default north); matters for belts, inserters, drills and pumps
-- returns: JSON {placed, position: {x, y}, direction?, left_in_inventory}. position is where it really is: the game snaps buildings to the grid.
-- returns: direction is missing for buildings that don't turn. Fails if the spot is blocked, and says what is there.
-- access: act
local me = storage.agent_body
if not (me and me.valid) then error("you have no body; call spawn_body first", 0) end
local prototype = prototypes.item[args.item]
if not prototype then error("the game has no item called " .. args.item, 0) end
local building = prototype.place_result
if not building then error(args.item .. " is not something you can place", 0) end
local inventory = me.get_main_inventory()
if inventory.get_item_count(args.item) == 0 then error("you are carrying no " .. args.item, 0) end

local directions = {north = defines.direction.north, east = defines.direction.east, south = defines.direction.south, west = defines.direction.west}
local direction = directions[args.direction or "north"]
if not direction then error("direction must be north, east, south or west, got " .. args.direction, 0) end

local position = {x = args.x, y = args.y}
local dx, dy = args.x - me.position.x, args.y - me.position.y
local distance = math.sqrt(dx * dx + dy * dy)
if distance > me.build_distance then
  error(string.format("that spot is %.1f tiles away; you can build up to %d tiles away", distance, me.build_distance), 0)
end

local surface = me.surface
if not surface.can_place_entity{name = building.name, position = position, direction = direction, force = me.force, build_check_type = defines.build_check_type.manual} then
  -- Say what is there instead of guessing why. A turned building swaps its width and height.
  local box = building.collision_box
  local w, h = math.max(-box.left_top.x, box.right_bottom.x), math.max(-box.left_top.y, box.right_bottom.y)
  if args.direction == "east" or args.direction == "west" then w, h = h, w end
  local area = {{args.x - w - 0.5, args.y - h - 0.5}, {args.x + w + 0.5, args.y + h + 0.5}}
  local there, seen = {}, {}
  for _, entity in pairs(surface.find_entities_filtered{area = area}) do
    local name = entity == me and "your own character" or entity.name
    -- Ore never blocks a building, so don't list it.
    if entity.type ~= "resource" and not seen[name] and #there < 8 then seen[name] = true; there[#there + 1] = name end
  end
  error(string.format("the game says %s can't go at x %.1f, y %.1f. On or touching that spot: %s; ground: %s",
    building.name, args.x, args.y, #there > 0 and table.concat(there, ", ") or "nothing", surface.get_tile(args.x, args.y).name), 0)
end

local made = surface.create_entity{name = building.name, position = position, direction = direction, force = me.force, raise_built = true}
if not made then error("the game did not create the " .. building.name .. "; you still have the item", 0) end
inventory.remove{name = args.item, count = 1}
local turned
if made.supports_direction then
  for name, value in pairs(directions) do if value == made.direction then turned = name end end
end
rcon.print(helpers.table_to_json{
  placed = made.name, position = {x = made.position.x, y = made.position.y}, direction = turned,
  left_in_inventory = inventory.get_item_count(args.item)
})
