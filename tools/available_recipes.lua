-- description: Lists recipes enabled for a player's force, including each recipe's ingredients and products; omits parameter and unresolved placeholder recipes.
-- input: player string optional - exact player name; omit only when exactly one player is online.
-- input: limit integer optional - maximum recipes to return, from 1 to 100 (default 50).
-- returns: JSON {player, total, shown, recipes: [{name, ingredients, products}]}. Recipe ingredient and product entries include their API fields such as type, name, amount or amount_min/amount_max, and probabilities.
-- returns: Recipes are sorted by name. total counts all enabled non-placeholder recipes; shown is the number returned. If shown < total, results were cut at limit.
-- access: read
if type(args.limit) ~= "nil" and (args.limit < 1 or args.limit > 100 or args.limit % 1 ~= 0) then
  error("limit must be an integer from 1 to 100", 0)
end

local player
if args.player then
  player = game.get_player(args.player)
  if not player then error("player not found: " .. args.player, 0) end
else
  local connected = game.connected_players
  if #connected ~= 1 then error("player is required unless exactly one player is online", 0) end
  player = connected[1]
end

local limit = args.limit or 50
local recipes = {}
for name, recipe in pairs(player.force.recipes) do
  if recipe.enabled and name ~= "recipe-unknown" and not string.match(name, "^parameter%-") then
    recipes[#recipes + 1] = {
      name = name,
      ingredients = recipe.ingredients,
      products = recipe.products
    }
  end
end

table.sort(recipes, function(a, b) return a.name < b.name end)
local total = #recipes
local shown = math.min(total, limit)
local result = {}
for i = 1, shown do result[i] = recipes[i] end

rcon.print(helpers.table_to_json({
  player = player.name,
  total = total,
  shown = shown,
  recipes = result
}))
