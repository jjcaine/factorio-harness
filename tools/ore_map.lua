-- description: Draws an ASCII map of one resource (ore) in a rectangle on a planet, one character per tile, to plan drill placement. Max 60x60 tiles.
-- input: planet string - lowercase planet name, e.g. nauvis
-- input: resource string - resource entity name, e.g. iron-ore
-- input: x1 integer - west edge tile x (inclusive)
-- input: y1 integer - north edge tile y (inclusive)
-- input: x2 integer - east edge tile x (inclusive)
-- input: y2 integer - south edge tile y (inclusive)
-- returns: JSON {resource, x1, y1, x2, y2, tiles, amount, rows: [string]}. rows[1] is tile row y1 (north), each string char i is tile x1+i-1.
-- returns: '#' = resource tile, '.' = none, 'B' = a non-resource entity of any force (building, tree, rock) covers that tile. tiles/amount = totals in the rectangle.
-- access: read
local s = game.surfaces[args.planet]
if not s then error("no such planet", 0) end
local x1, y1, x2, y2 = math.floor(args.x1), math.floor(args.y1), math.floor(args.x2), math.floor(args.y2)
if x2 < x1 or y2 < y1 then error("x2/y2 must be >= x1/y1", 0) end
if x2 - x1 > 59 or y2 - y1 > 59 then error("max 60x60", 0) end
local area = {{x1, y1}, {x2 + 1, y2 + 1}}
local grid = {}
for y = y1, y2 do grid[y] = {} for x = x1, x2 do grid[y][x] = "." end end
local tiles, amount = 0, 0
for _, e in pairs(s.find_entities_filtered{area = area, name = args.resource}) do
  local x, y = math.floor(e.position.x), math.floor(e.position.y)
  if grid[y] and grid[y][x] then grid[y][x] = "#" tiles = tiles + 1 amount = amount + e.amount end
end
for _, e in pairs(s.find_entities_filtered{area = area}) do
  if e.type ~= "resource" and e.type ~= "character" then
    local b = e.bounding_box
    for y = math.floor(b.left_top.y + 0.01), math.ceil(b.right_bottom.y - 0.01) - 1 do
      for x = math.floor(b.left_top.x + 0.01), math.ceil(b.right_bottom.x - 0.01) - 1 do
        if grid[y] and grid[y][x] then grid[y][x] = "B" end
      end
    end
  end
end
local rows = {}
for y = y1, y2 do rows[#rows + 1] = table.concat(grid[y]) end
rcon.print(helpers.table_to_json({resource = args.resource, x1 = x1, y1 = y1, x2 = x2, y2 = y2, tiles = tiles, amount = amount, rows = rows}))
