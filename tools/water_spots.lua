-- description: Finds the nearest spots where an offshore pump can be built (water edge) around a point, checked with the game's own placement rules for the player force. Use it to place offshore pumps for steam power.
-- input: planet string - lowercase planet name, e.g. nauvis
-- input: x number - search center, tiles
-- input: y number - search center, tiles (+y is south)
-- input: radius number optional - search radius in tiles, 5 to 100 (default 40)
-- returns: JSON {water_tiles, spots:[{x, y, direction, distance}]}. x,y is the pump's center as given to place; direction is north/east/south/west (pass it to place).
-- returns: spots sorted nearest first, at most 8, at least 3 tiles apart. water_tiles = water tiles found in the radius; 0 means no water there. Empty spots with water present means the edge is blocked.
-- access: read
local s = game.surfaces[args.planet]
if not s then error("no such planet", 0) end
local cx, cy = args.x, args.y
local r = math.max(5, math.min(100, args.radius or 40))
local tiles = s.find_tiles_filtered{position = {cx, cy}, radius = r, collision_mask = "water_tile"}
local cand = {}
local seen = {}
for _, t in pairs(tiles) do
  local p = t.position
  for dx = -1, 1 do for dy = -1, 1 do
    local k = (p.x + dx) .. "," .. (p.y + dy)
    if not seen[k] then seen[k] = true
      local px, py = p.x + dx + 0.5, p.y + dy + 0.5
      cand[#cand + 1] = {x = px, y = py, d = math.sqrt((px - cx) ^ 2 + (py - cy) ^ 2)}
    end
  end end
end
table.sort(cand, function(a, b) return a.d < b.d end)
local dirs = {north = defines.direction.north, east = defines.direction.east, south = defines.direction.south, west = defines.direction.west}
local spots = {}
for _, c in ipairs(cand) do
  if #spots >= 8 then break end
  local far = true
  for _, sp in pairs(spots) do if math.abs(sp.x - c.x) < 3 and math.abs(sp.y - c.y) < 3 then far = false break end end
  if far then
    for dn, dv in pairs(dirs) do
      if s.can_place_entity{name = "offshore-pump", position = {c.x, c.y}, direction = dv, force = "player", build_check_type = defines.build_check_type.manual} then
        spots[#spots + 1] = {x = c.x, y = c.y, direction = dn, distance = math.floor(c.d * 10) / 10}
        break
      end
    end
  end
end
rcon.print(helpers.table_to_json({water_tiles = #tiles, spots = spots}))
