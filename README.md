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
Since mobs are dropping stuff, I fleshed out some of the bank functions. Deposit/withdraw gold, store/retrieve items. Depositing gold becomes important now that death would make you lose all your gold. Future events will offer reasons to bring gold into the dungeon (things to buy, bribing intelligent monsters, etc), so just dumping it all in the bank may not be the best route to take. Still need to add equipping gear to the bank.
Characters still don't receive damage from enemy attacks (though the plumbing is there for it), since I'm still testing ideas. Added a god mode toggle.
Working on the town made me think about moving from town to town to tackle different dungeons instead of just one super deep dungeon. So I reworked the message system and pulled it out of the root app into its own mod. Then I pulled all of the Town functions out into its own mod, pushed the town data into a JSON file, and loaded the Town dynamically. The Town actions work from a set of pre-defined actions that can be referenced/activate from various city location entries. I then adjusted the dungeon to work with this local town data instead.
Anyone wanting to add a new town and dungeon can now do so. Towns load their own data from a directory containing all of the JSON files unique to the town/dungeon. Dungeons populate treasure items from the common/uncommon globabl lists, and all rarer items are town/dungeon specific. The global database is populated on load from the global list and each of the town lists so items from one town exist no matter where you go. The town has a definable "start" location and a "wake" location for after defeat in the dungeon. "Level 1" of the dungeon can now be assigned to an arbitrary difficulty level (so level 1 can actually be a notional level 20). There is a level check that warns of the disparity when trying to enter a dungeon to at least warn the player (it will still let you enter at your own peril). It just seemed very in genre for this kind of thing.
After that side trip, I finished off the trap events, adding two types of traps, auto and search based. Now seemingly empty rooms may trigger a trap when searched. Trap data is fed from a traps JSON that controls language, timing, level, and effect (they can do more than just damage, reducing skills, or applying status effects). Traps have a chance to drop treasure when they are defeated, not if they go off.
The status effect idea got me planning out Boosts, short term benefits that only last a number of rooms. So a character could use a potion of strength that adds to damage for a number of cards. Ultimately I put the whole thing off and moved to working on the already planned out item uses.
Items are currently working, activating based on text keys. With the exception of items that emulate abilities... because abilities don't exist yet. As a side note, rarity is based on an idea of what "rare" is for a particular game level. For example, bandages might be a common healing item at level 1, but a major healing potion might be common for level 20, so both are listed as common). I am still considering how to make shops work.
I then moved to making gear usable. Gear items can now be equipped and unequipped at the bank. Removed/replaced items go straight into the bank (hence why gear changing goes on at the bank).
While playtesting, I noticed that there was no way to check your current gear, which makes deciding on whether to keep or ditch a piece of gear more difficult. I added a global function to show current gear and a short description of what the items is providing.
At this point, I realized that my app.rs code was getting particularly long, so I moved the rendering code out into its own ui module. I have some holdover functions that could probably use being moved to combat.rs. I am also reaching a point where I will likely restructure the code locations to ease navigating the files themselves.
I took part of the long weekend to restructure the code into modules for better readability. I grouped the chunks that I felt were related enough to co-exist made them visible to the other parts of the program. Time consuming, but not overly difficult.
After this I moved to the abilties, initially architecting the functionality of the abilities (costs, cooldowns, functionality) and divided them into disciplines that kind of act as an initial class when the first one is purchased. Abilities track uses that decide when an ability can rank up. Ranked up abilities perform better, doing/resisting more damage, having a shorter cooldown, etc. New abilities can be opened up in a a discipline when the characters level at the guild rises to a high enough level. I improved one piece at a time, testing the functionality as I went along. With the bones laid out, the game is almost ready to move into an expansion phase.
I added guild/character level functions in order to test the ranking system for abilities. XP is tied to a dungeon run and that pool is lost if the character is defeated. In the town, I adjusted the guild menu to add a level increase function. Relatively easy since the Town groundwork was already laid.


The current roadmap:
\
- Expand town functions (still need rumours, message board, shop functionality, and the sleep/save function)
- Add additional item capabilities
- Add alternate exploration events
- Expand dungeon data to increase the depth of the dungeon (currently only 5 levels)
- Expand item data
- Expand mob data
- Expand disciplines and abilities
- Write modding documentation
