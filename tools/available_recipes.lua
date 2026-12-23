-- description: Lists recipes enabled for a player's force with ingredients and products
-- input: player string optional
-- input: limit integer optional
-- access: read
local player
if args.player then
  player = game.get_player(args.player)
  if not player then error("Player not found: " .. args.player, 0) end
else
  local connected = game.connected_players
  if #connected ~= 1 then
    error("Specify player when zero or multiple players are online", 0)
  end
  player = connected[1]
end

local limit = args.limit or 50
if limit < 1 or limit > 100 then
  error("limit must be between 1 and 100", 0)
end

local names = {}
local recipes = player.force.recipes
for name, recipe in pairs(recipes) do
  if recipe.enabled then
    names[#names + 1] = name
  end
end
table.sort(names)

local result = {
  player = player.name,
  force = player.force.name,
  total_enabled = #names,
  shown = math.min(#names, limit),
  recipes = {}
}
for i = 1, result.shown do
  local recipe = recipes[names[i]]
  result.recipes[#result.recipes + 1] = {
    name = names[i],
    ingredients = recipe.ingredients,
    products = recipe.products
  }
end

rcon.print(helpers.table_to_json(result))
