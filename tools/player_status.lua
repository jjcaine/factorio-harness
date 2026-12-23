-- description: Reports a player's connection state, controller, physical surface and position, plus character health when a character exists.
-- input: player string - exact player name; may identify an online or offline player.
-- returns: JSON {player, connected, controller, surface, position: {x, y}, character}. Position is the physical controller's location in tiles, with +y south. controller is a readable controller name. character is false when no character exists, otherwise {name, health, max_health}.
-- access: read
if type(args.player) ~= "string" or args.player == "" then
  error("player is required", 0)
end
local player = game.get_player(args.player)
if not player then error("player not found: " .. args.player, 0) end

local controller
for name, value in pairs(defines.controllers) do
  if value == player.controller_type then
    controller = name
    break
  end
end
controller = controller or tostring(player.controller_type)

local position = player.physical_position
local character = player.character
local characterInfo = false
if character then
  characterInfo = {
    name = character.name,
    health = character.health,
    max_health = character.max_health
  }
end

rcon.print(helpers.table_to_json({
  player = player.name,
  connected = player.connected,
  controller = controller,
  surface = player.physical_surface.name,
  position = {x = position.x, y = position.y},
  character = characterInfo
}))
