-- description: Creates your own character in the game, standing next to a human player. You need it before you can mine, place, put or take. It starts with an empty inventory, can be hurt and can die. Call this only when the game state says you have no body. Then call `look` to see what is within reach.
-- input: near string optional - player name to appear next to; required unless exactly one player is online
-- returns: JSON {surface, position: {x, y}, next_to}. Position is the center of your character, in tiles.
-- returns: Fails if you already have a body, and says where it is.
-- access: act
local old = storage.agent_body -- `storage` is saved with the game, so the body is remembered after a restart
if old and old.valid then
  error(string.format("you already have a body, on %s at x %.1f, y %.1f", old.surface.name, old.position.x, old.position.y), 0)
end

local player
if args.near then
  player = game.get_player(args.near)
  if not player or not player.connected then error("no player called " .. args.near .. " is online", 0) end
else
  if #game.connected_players ~= 1 then
    error(#game.connected_players .. " players are online; name one in `near`", 0)
  end
  player = game.connected_players[1]
end

local surface = player.physical_surface
local spot = surface.find_non_colliding_position("character", player.physical_position, 10, 0.5)
if not spot then error("no free spot within 10 tiles of " .. player.name, 0) end
local me = surface.create_entity{name = "character", position = spot, force = player.force}
if not me then error("the game did not create a character at x " .. spot.x .. ", y " .. spot.y, 0) end
me.name_tag = "agent"
me.color = {r = 1, g = 0.5, b = 0}
storage.agent_body = me

rcon.print(helpers.table_to_json{
  surface = surface.name, position = {x = me.position.x, y = me.position.y}, next_to = player.name
})
