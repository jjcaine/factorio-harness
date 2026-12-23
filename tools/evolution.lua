-- description: Read how far enemies have evolved on a planet. Use it to judge how strong the biters are now.
-- input: planet string - lowercase planet name, e.g. nauvis; it must exist in this game already
-- returns: one number from 0 to 1, the evolution factor. Higher means stronger enemies; 0.07 is usually said as 7%.
-- access: read

if not game.surfaces[args.planet] then error("no such planet in this game: " .. args.planet, 0) end
rcon.print(game.forces.enemy.get_evolution_factor(args.planet))
