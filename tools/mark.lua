-- description: Place a tag on the map, shown as `[agent] <text>` (text max 100 characters). Returns the tag's id; `unmark` needs it to remove the tag. For a player's own location, call `position` first.
-- input: planet string
-- input: x number
-- input: y number
-- input: text string
-- access: act

local surface = game.surfaces[args.planet]
if not surface then error("no such planet in this game: " .. args.planet, 0) end
-- Count characters, not bytes: accents and emoji take several bytes each.
local _, length = args.text:gsub("[^\128-\191]", "")
if not args.text:find("%S") or length > 100 then error("text must be 1 to 100 characters", 0) end

-- Factorio happily tags unexplored map, so check first. Maps are explored in 32x32 chunks.
local force = game.forces.player
if not force.is_chunk_charted(surface, {math.floor(args.x / 32), math.floor(args.y / 32)}) then
  error("that part of the map is unexplored", 0)
end

local tag = force.add_chart_tag(surface, {position = {args.x, args.y}, text = "[agent] " .. args.text})
if not tag then error("the game refused to place a tag there", 0) end
rcon.print("tag placed, id " .. tag.tag_number)
