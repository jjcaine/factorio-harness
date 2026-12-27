-- description: Scans for enemy (biter) forces around a point: nests grouped into clusters of spawners and worms, and roaming enemy units. Use it to see where attacks come from and how big nests are.
-- input: planet string - lowercase planet name, e.g. nauvis
-- input: x number - center of the scan, tiles
-- input: y number - center of the scan, tiles (+y is south)
-- input: radius number optional - scan radius in tiles, 10 to 500 (default 200)
-- returns: JSON {center:{x,y}, radius, nests:[{x,y,distance,spawners,worms,names:{name:count}}], units:{total, by_name:{name:count}, nearest:[{name,x,y,distance}]}}.
-- returns: nests = enemy spawners and worms clustered within 20 tiles of each other; x,y is the cluster average; sorted nearest first, at most 15. units.nearest is the 10 closest units. Empty lists mean nothing found (only charted/generated areas are searched).
-- access: read
local s = game.surfaces[args.planet]
if not s then error("no such planet", 0) end
local cx, cy = args.x, args.y
local r = math.max(10, math.min(500, args.radius or 200))
local ents = s.find_entities_filtered{position = {cx, cy}, radius = r, force = "enemy"}
local clusters, units, by_name = {}, {}, {}
local total = 0
local function d(x, y) return math.sqrt((x - cx) ^ 2 + (y - cy) ^ 2) end
for _, e in pairs(ents) do
  local p = e.position
  if e.type == "unit-spawner" or e.type == "turret" then
    local best
    for _, c in pairs(clusters) do
      if math.abs(c.x - p.x) < 20 and math.abs(c.y - p.y) < 20 then best = c break end
    end
    if not best then best = {sx = 0, sy = 0, n = 0, spawners = 0, worms = 0, names = {}, x = p.x, y = p.y} clusters[#clusters + 1] = best end
    best.sx, best.sy, best.n = best.sx + p.x, best.sy + p.y, best.n + 1
    best.x, best.y = best.sx / best.n, best.sy / best.n
    if e.type == "unit-spawner" then best.spawners = best.spawners + 1 else best.worms = best.worms + 1 end
    best.names[e.name] = (best.names[e.name] or 0) + 1
  elseif e.type == "unit" then
    total = total + 1
    by_name[e.name] = (by_name[e.name] or 0) + 1
    units[#units + 1] = {name = e.name, x = math.floor(p.x * 10) / 10, y = math.floor(p.y * 10) / 10, distance = math.floor(d(p.x, p.y) * 10) / 10}
  end
end
local nests = {}
for _, c in pairs(clusters) do
  nests[#nests + 1] = {x = math.floor(c.x), y = math.floor(c.y), distance = math.floor(d(c.x, c.y)), spawners = c.spawners, worms = c.worms, names = c.names}
end
table.sort(nests, function(a, b) return a.distance < b.distance end)
while #nests > 15 do table.remove(nests) end
table.sort(units, function(a, b) return a.distance < b.distance end)
while #units > 10 do table.remove(units) end
rcon.print(helpers.table_to_json({center = {x = cx, y = cy}, radius = r, nests = nests, units = {total = total, by_name = by_name, nearest = units}}))
