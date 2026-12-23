-- description: Where each online player's character is standing right now. Call it again whenever you need a position; players move.
-- returns: JSON [{name, planet, x, y}], one per online player, in whole tiles. +x is east, +y is south. If no one is on, the text "nobody is online".
-- returns: It's where the character's body is, even if the player is looking at another part of the map.
-- access: read

local out = {}
for _, p in pairs(game.connected_players) do
  -- physical_position is the character's body, even while the player looks at the map elsewhere.
  table.insert(out, {
    name = p.name,
    planet = p.physical_surface.name,
    x = math.floor(p.physical_position.x),
    y = math.floor(p.physical_position.y),
  })
end
if #out == 0 then
  rcon.print("nobody is online")
else
  rcon.print(helpers.table_to_json(out))
end
