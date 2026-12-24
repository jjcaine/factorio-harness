-- description: Your character mines the nearest thing with this name within its reach, by hand: ore, trees, rocks, or a building of your own team (which picks it up, with its contents). Don't pick up buildings a human placed unless they asked.
-- input: name string - what to mine, such as iron-ore, coal, stone or stone-furnace; "tree" means any tree
-- input: count integer optional - how many times to mine, 1 to 10 (default 1). For ore that is one ore each; otherwise one tree, rock or building each.
-- returns: JSON {gained: {item: count}, times, left_in_reach, stopped?}. gained is measured from your inventory before and after.
-- returns: left_in_reach is what is still there to mine from where you stand: ore units for ore, otherwise a number of things. stopped says why it ended early.
-- returns: Fails if nothing was mined, and says how far away the nearest one is.
-- access: act
local me = storage.agent_body
if not (me and me.valid) then error("you have no body; call spawn_body first", 0) end
local count = args.count or 1
if count < 1 or count > 10 then error("count must be 1 to 10, got " .. count, 0) end

local filter = {}
if args.name == "tree" then
  filter.type = "tree"
elseif prototypes.entity[args.name] then
  filter.name = args.name
else
  error("the game has nothing called " .. args.name, 0)
end
local is_ore = filter.name and prototypes.entity[args.name].type == "resource"
-- Mining ore by hand reaches less far than everything else.
local reach = is_ore and me.resource_reach_distance or me.reach_distance

local function distance(entity)
  local dx, dy = entity.position.x - me.position.x, entity.position.y - me.position.y
  return math.sqrt(dx * dx + dy * dy)
end

-- Everything that matches within `radius`, except characters and other teams' things.
local function find(radius)
  filter.position, filter.radius = me.position, radius
  local found = {}
  for _, entity in pairs(me.surface.find_entities_filtered(filter)) do
    local ours = entity.force == me.force or entity.force.name == "neutral"
    if ours and entity.type ~= "character" then found[#found + 1] = entity end
  end
  table.sort(found, function(a, b) return distance(a) < distance(b) end)
  return found
end

local inventory = me.get_main_inventory()
local function contents()
  local counts = {}
  for _, item in pairs(inventory.get_contents()) do
    local name = item.quality == "normal" and item.name or item.name .. " (" .. item.quality .. ")"
    counts[name] = item.count
  end
  return counts
end

local before, times, stopped = contents(), 0, nil
for _ = 1, count do
  local target = find(reach)[1]
  if not target then
    local nearest = find(100)[1]
    stopped = "no " .. args.name .. " within reach (" .. string.format("%.1f", reach) .. " tiles)" .. (nearest
      and string.format("; the nearest is %.1f tiles away at x %.1f, y %.1f", distance(nearest), nearest.position.x, nearest.position.y)
      or "; none within 100 tiles")
    break
  end
  -- mine_entity returns false for ore that still has some left, even when it worked. So look at what changed.
  local amount, items = is_ore and target.amount, inventory.get_item_count()
  me.mine_entity(target, false)
  local mined = not target.valid or (is_ore and target.amount < amount) or inventory.get_item_count() > items
  if not mined then
    stopped = string.format("mining the %s at x %.1f, y %.1f changed nothing; your inventory has %d empty slots",
      target.name, target.position.x, target.position.y, inventory.count_empty_stacks())
    break
  end
  times = times + 1
end
if times == 0 then error(stopped, 0) end

local gained = {}
for name, now in pairs(contents()) do
  if now > (before[name] or 0) then gained[name] = now - (before[name] or 0) end
end
local left = 0
for _, entity in pairs(find(reach)) do left = left + (is_ore and entity.amount or 1) end
rcon.print(helpers.table_to_json{gained = gained, times = times, left_in_reach = left, stopped = stopped})
