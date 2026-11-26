## __Rust Adventure__

### __Name__: Chris Carson

### __Summary__:
Rust adventure (RAD) is a text-based adventure game in the style of MUDs, adventure, and Legend of the Red Dragon. The core game loop is to explore the dungeon, improve your character, and explore the dungeon some more. There is no deep storytelling, just a fun way to spend a little bit of time. RAD uses a more real time approach for attacks along with a skill system for traps and other events.

### __Installation and Running__:
It's rust, assuming you have everything installed:
`cargo run`

### __Core Game Concepts__:
The whole game revolves around making runs into a dungeon and returning back up to the surface. Levels are intended to be randomized to keep them interesting. Every dungeon run should touch into the theme of "risk vs reward". Do I explore one more room and risk losing everything from the run? Did I have trouble getting to the boss door, so should I turn back and come later? Do I want to fill my inventory with items that might be useful at the risk of not being able to take a cool item I found with me? Do I take the item and drop a stack of healing potions?

### __Approach__:
The original intent of RAD was to get some experience moving into Rust as a language and it kind of expanded from there. The initial idea I had was to work with a more MUD centric type of game, but I wanted something that would play faster and that I could just walk away from. That meant randomly generated content and a relatively short game loop. 
I picked a text UI framework for Rust, ratatui, to ease the process. I designed the screen split and then did the UI layout. I moved from there to the "movement" handling between locations. Then worked on adding dynamic elements with data read from JSON files into hashmaps and make the database globally accessible.
I added the deck generation function that builds each dungeon level out, populating it with a fixed percentage of monsters, events, and nothing happening. If there is a boss mob available on this level, it gets added as a monster event at the end of the deck, then the stairs down are added at the very end (so the stairs down are always at the end, boss or not).
Combat is fully functioning, but I found that you could just hammer the attack button and blow through every combat encounter. I added a cooldown timer to limit attacks (which works well with the heartbeat mechanic anyway). Defeated mobs drop a treasure event in a room that needs to be searched (forget to search, lose your treasure). Added the basic death mechanic, lose your gold (probably lose all or randomly something from inventory at a later time) and revive at the temple in town.
Added a temple area to the town to revive at, maybe for future purchases related to healing or blessings.
Since mobs are dropping stuff, I fleshed out some of the bank functions. Deposit/withdraw gold, store/retrieve items. Depositing gold become important now that death would make you lose all your gold. Future events will offer reasons to bring gold into the dungeon (things to buy, bribing intelligent monsters, etc), so just dumping it all in the bank may not be the best route to take. Still need to add equipping gear to the bank.
Characters still don't receive damage from enemy attacks (though the plumbing is there for it), since I'm still testing ideas. Maybe I'll add a god mode toggle...

The current roadmap:
\
- Expand town functions
- Grant XP rewards for combat completion
- Add character improvement functions (new training, skills, spells, and abilities)
- Add alternate exploration events
- Expand dungeon data to increase the depth of the dungeon (currently only 5 levels)
