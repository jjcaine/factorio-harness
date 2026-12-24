-- description: Your character walks in a straight line to a spot and stops close to it, at about 9 tiles per second. Use it when something is out of reach; get coordinates from `find` or `look`. It can't go around obstacles: if it gets stuck, walk to a spot beside the obstacle first.
-- input: x number - where to go, in tiles
-- input: y number - where to go, in tiles; +y is south
-- input: within number optional - stop when this close to the spot, 2 to 10 tiles (default 2)
-- returns: JSON {arrived, position: {x, y}, distance_left, walked, stopped?}. position is where you are now. Comes back when the walk is over.
-- returns: arrived false means it stopped early: stopped says why, and what is in the way. It gives up after 20 seconds; call it again to go on.
-- access: act

-- Walking takes time, so the harness runs this file again and again until it stops printing "NOT DONE".
-- `attempt` is 1 the first time. What we need to remember in between is kept in storage.agent_walk.
local me = storage.agent_body
if not (me and me.valid) then
  error(attempt == 1 and "you have no body; call spawn_body first" or "your character died or was removed on the way", 0)
end
local within = args.within or 2
if within < 2 or within > 10 then -- we check about 3 times a second, and walk almost 3 tiles in between
  error("within must be 2 to 10, got " .. within, 0)
end

local dx, dy = args.x - me.position.x, args.y - me.position.y
local distance = math.sqrt(dx * dx + dy * dy)
if attempt == 1 then
  storage.agent_walk = {started = game.tick, from = {x = me.position.x, y = me.position.y}, closest = distance, closest_tick = game.tick}
end
local walk = storage.agent_walk
if distance < walk.closest - 0.1 then walk.closest, walk.closest_tick = distance, game.tick end

local stopped
if distance > within then
  if game.tick - walk.closest_tick > 45 then -- no closer for 0.75 seconds
    local there, seen = {}, {}
    for _, entity in pairs(me.surface.find_entities_filtered{position = me.position, radius = 2.5}) do
      -- Only things a character bumps into; ore and items on the ground don't count.
      if entity ~= me and entity.prototype.collision_mask.layers.player and not seen[entity.name] then
        seen[entity.name] = true
        there[#there + 1] = string.format("%s at x %.1f, y %.1f", entity.name, entity.position.x, entity.position.y)
      end
    end
    for _, tile in pairs(me.surface.find_tiles_filtered{position = me.position, radius = 2}) do
      if tile.collides_with("player") and not seen[tile.name] then
        seen[tile.name] = true
        there[#there + 1] = tile.name
      end
    end
    stopped = "stuck. Next to you: " .. (#there > 0 and table.concat(there, "; ") or "nothing that blocks walking")
  elseif game.tick - walk.started > 20 * 60 then
    stopped = "20 seconds are up"
  else
    -- Aim again every time. Directions are numbers: 0 is north, clockwise, 16 to a full turn; walking uses every second one.
    local direction = math.floor(math.atan2(dx, -dy) / (math.pi / 4) + 0.5) % 8 * 2
    me.walking_state = {walking = true, direction = direction}
    rcon.print("NOT DONE")
    return
  end
end

me.walking_state = {walking = false, direction = me.walking_state.direction}
storage.agent_walk = nil
local fx, fy = me.position.x - walk.from.x, me.position.y - walk.from.y
local function halves(number) return math.floor(number * 2 + 0.5) / 2 end
rcon.print(helpers.table_to_json{
  arrived = stopped == nil, position = {x = me.position.x, y = me.position.y},
  distance_left = halves(distance), walked = halves(math.sqrt(fx * fx + fy * fy)), stopped = stopped
})
