-- description: Your character crafts something by hand from what it carries, and waits until it is finished. Missing parts are crafted too if you carry what they are made of: iron plates alone are enough for a transport-belt, which also needs a gear. Can't smelt (use a furnace) or use fluids.
-- input: recipe string - what to craft, such as stone-furnace or iron-gear-wheel
-- input: count integer optional - how many times to craft it, 1 to 100 (default 1). Some recipes make more than one item each time, such as transport-belt (2).
-- returns: JSON {gained: {item: count}, used: {item: count}, seconds, stopped?}. gained and used are measured from your inventory before and after; seconds is game time, to the nearest half.
-- returns: stopped says why you got less than you asked for. It gives up after 20 seconds: what is finished stays in your inventory, the rest is cancelled and its ingredients come back. Call it again to go on.
-- returns: Fails if nothing could be started, and says which ingredients you need and have.
-- access: act

local LONGEST = 20 -- seconds. The harness itself stops waiting after 30 (`send_to_game` in src/lua_tools.rs), so stay below that.

-- Crafting takes time, so the harness runs this file again and again until it stops printing "NOT DONE".
-- `attempt` is 1 the first time. What we need to remember in between is kept in storage.agent_craft.
local me = storage.agent_body
if not (me and me.valid) then
  error(attempt == 1 and "you have no body; call spawn_body first" or "your character died or was removed while crafting", 0)
end

local function contents()
  local counts = {}
  for _, item in pairs(me.get_main_inventory().get_contents()) do
    local name = item.quality == "normal" and item.name or item.name .. " (" .. item.quality .. ")"
    counts[name] = item.count
  end
  return counts
end

if attempt == 1 then
  local count = args.count or 1
  if count < 1 or count > 100 then error("count must be 1 to 100, got " .. count, 0) end
  local recipe = me.force.recipes[args.recipe]
  if not recipe then error("the game has no recipe called " .. args.recipe, 0) end
  if not recipe.enabled then error("your team hasn't researched " .. args.recipe .. " yet", 0) end
  if me.crafting_queue_size > 0 then error("you are still crafting something else; try again in a few seconds", 0) end

  local by_hand = false
  for _, category in pairs(recipe.categories) do
    if me.prototype.crafting_categories[category] then by_hand = true end
  end
  if not by_hand then
    error(args.recipe .. " can't be made by hand; it needs a machine that does: " .. table.concat(recipe.categories, ", "), 0)
  end
  local speed = 1 + me.force.manual_crafting_speed_modifier + me.character_crafting_speed_modifier
  if recipe.energy / speed > LONGEST then
    error(string.format("one %s takes %.0f seconds by hand, and this tool gives up after %d", args.recipe, recipe.energy / speed, LONGEST), 0)
  end

  local before = contents()
  local started = me.begin_crafting{recipe = args.recipe, count = count, silent = true}
  local short
  if started < count then
    local needs = {}
    for _, part in pairs(recipe.ingredients) do
      needs[#needs + 1] = string.format("%s %d (you have %d)", part.name, part.amount * count, before[part.name] or 0)
    end
    short = string.format("you carry enough for %d of %d; %d needs %s", started, count, count, table.concat(needs, ", "))
    if started == 0 then error(short, 0) end
  end
  storage.agent_craft = {started = game.tick, before = before, short = short}
end

local craft = storage.agent_craft
local stopped = craft.short
if me.crafting_queue_size > 0 then
  if game.tick - craft.started < LONGEST * 60 then
    rcon.print("NOT DONE")
    return
  end
  local left = 0
  for _, item in pairs(me.crafting_queue) do
    if not item.prerequisite then left = left + item.count end
  end
  -- Cancel from the back: what you asked for comes last, after the parts it needs.
  while me.crafting_queue_size > 0 do
    local last = me.crafting_queue_size
    me.cancel_crafting{index = last, count = me.crafting_queue[last].count}
  end
  stopped = LONGEST .. " seconds are up; cancelled the last " .. left .. (craft.short and ". Also, " .. craft.short or "")
end

local gained, used, now = {}, {}, contents()
for name, amount in pairs(now) do
  local change = amount - (craft.before[name] or 0)
  if change > 0 then gained[name] = change end
end
for name, amount in pairs(craft.before) do
  local change = amount - (now[name] or 0)
  if change > 0 then used[name] = change end
end
storage.agent_craft = nil
rcon.print(helpers.table_to_json{
  gained = gained, used = used, seconds = math.floor((game.tick - craft.started) / 30 + 0.5) / 2, stopped = stopped
})
