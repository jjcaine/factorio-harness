-- description: Maps resources and water within 250 tiles; limit caps deposits returned (default 12), water capped at 4
-- input: planet string
-- input: limit integer optional
-- access: read
local player = nil
for _, candidate in pairs(game.connected_players) do
  if candidate.surface.name == args.planet then
    player = candidate
    break
  end
end
if not player then error("No connected player on planet " .. args.planet, 0) end

local pos = player.position
local radius = 250
local resources = player.surface.find_entities_filtered{
  type = "resource",
  position = pos,
  radius = radius
}
local by_name = {}
for _, entity in pairs(resources) do
  local name = entity.name
  local cells = by_name[name]
  if not cells then cells = {}; by_name[name] = cells end
  local x = math.floor(entity.position.x)
  local y = math.floor(entity.position.y)
  local key = x .. "," .. y
  cells[key] = {x = x, y = y, amount = entity.amount}
end

local function clusters(by_cells, include_amount)
  local output = {}
  for name, cells in pairs(by_cells) do
    local seen = {}
    for key, start in pairs(cells) do
      if not seen[key] then
        local queue = {start}
        seen[key] = true
        local head = 1
        local cluster = {
          name = name, tiles = 0, amount = 0, closest_distance = nil,
          x = nil, y = nil, min_x = start.x, max_x = start.x,
          min_y = start.y, max_y = start.y
        }
        while head <= #queue do
          local cell = queue[head]
          head = head + 1
          cluster.tiles = cluster.tiles + 1
          if include_amount then cluster.amount = cluster.amount + (cell.amount or 0) end
          cluster.min_x = math.min(cluster.min_x, cell.x)
          cluster.max_x = math.max(cluster.max_x, cell.x)
          cluster.min_y = math.min(cluster.min_y, cell.y)
          cluster.max_y = math.max(cluster.max_y, cell.y)
          local dx = cell.x + 0.5 - pos.x
          local dy = cell.y + 0.5 - pos.y
          local distance = math.sqrt(dx * dx + dy * dy)
          if not cluster.closest_distance or distance < cluster.closest_distance then
            cluster.closest_distance = distance
            cluster.x = cell.x
            cluster.y = cell.y
          end
          for ox = -1, 1 do
            for oy = -1, 1 do
              if ox ~= 0 or oy ~= 0 then
                local nx = cell.x + ox
                local ny = cell.y + oy
                local neighbor = cells[nx .. "," .. ny]
                local neighbor_key = nx .. "," .. ny
                if neighbor and not seen[neighbor_key] then
                  seen[neighbor_key] = true
                  queue[#queue + 1] = neighbor
                end
              end
            end
          end
        end
        output[#output + 1] = cluster
      end
    end
  end
  table.sort(output, function(a, b)
    if a.closest_distance == b.closest_distance then
      if a.name == b.name then return a.tiles > b.tiles end
      return a.name < b.name
    end
    return a.closest_distance < b.closest_distance
  end)
  return output
end

local deposits = clusters(by_name, true)
local water_names = {}
for name, _ in pairs(prototypes.tile) do
  if string.find(name, "water", 1, true) then
    water_names[#water_names + 1] = name
  end
end
local water_cells = {}
for _, tile in pairs(player.surface.find_tiles_filtered{
  name = water_names,
  position = pos,
  radius = radius
}) do
  local x = math.floor(tile.position.x)
  local y = math.floor(tile.position.y)
  water_cells[x .. "," .. y] = {x = x, y = y}
end
local water = clusters({water = water_cells}, false)

local limit = math.max(1, args.limit or 12)
local result = {
  center = {x = pos.x, y = pos.y},
  radius = radius,
  deposits = {},
  water = {}
}
for i = 1, math.min(limit, #deposits) do
  result.deposits[#result.deposits + 1] = deposits[i]
end
for i = 1, math.min(4, #water) do
  result.water[#result.water + 1] = water[i]
end
rcon.print(helpers.table_to_json(result))
