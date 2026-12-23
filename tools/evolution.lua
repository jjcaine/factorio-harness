-- description: Read the enemy evolution factor (0 to 1) on a planet. Higher means stronger biters. Planet names are lowercase, e.g. nauvis.
-- input: planet string
-- access: read

if not game.surfaces[args.planet] then error("no such planet in this game: " .. args.planet, 0) end
rcon.print(game.forces.enemy.get_evolution_factor(args.planet))
