package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

final class GroveTrace {
    private static void trace(String mode, String step, Game game, Player p, Card target, Card other) {
        StringBuilder shroud = new StringBuilder();
        for (Card c : p.getCardsIn(ZoneType.Battlefield)) {
            if (c.getName().equals("Sterling Grove")) shroud.append(c.getAmountOfKeyword(Keyword.SHROUD));
        }
        var library = p.getCardsIn(ZoneType.Library);
        System.out.printf("TRACE grove-%s-%s|%s/%d/%d|%d|%d|%d|%s%n", mode, step, shroud,
                target.getAmountOfKeyword(Keyword.SHROUD), other.getAmountOfKeyword(Keyword.SHROUD),
                game.getStack().size(), p.getCardsIn(ZoneType.Graveyard).size(), library.size(),
                library.isEmpty() ? "-" : library.get(0).getName());
    }

    private static void arcadeState(int doors, String spell, String step, Game g, Player p, Card bear, Card opposing) {
        Card pending = g.getCardsIn(ZoneType.Stack).stream().filter(c -> c.getName().equals(spell)).findFirst().orElse(null);
        Card entered = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals(spell)).findFirst().orElse(null);
        System.out.printf("TRACE arcade-%d-%s-%s|%b/%b/%b|%d|%b/%b|%d%n", doors, spell, step,
                bear.isEnchantment(), opposing.isEnchantment(), p.getLandsInPlay().get(0).isEnchantment(),
                g.getStack().size(), pending != null && pending.isEnchantment(), entered != null && entered.isEnchantment(),
                bear.getCounters(forge.game.card.CounterEnumType.P1P1));
    }

    private static void doors(CastingTrace t, int doors, String spell) {
        Game game = t.initAndCreateGame();
        Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0);
        var room = t.addCard("Secret Arcade", p);
        var mask = java.util.EnumSet.noneOf(forge.card.CardStateName.class);
        if ((doors & 1) != 0) mask.add(forge.card.CardStateName.LeftSplit);
        if ((doors & 2) != 0) mask.add(forge.card.CardStateName.RightSplit);
        room.setUnlockedRooms(mask);
        room.updateRooms();
        t.addCards("Forest", 2, p); t.addCards("Plains", 4, p);
        var bear = t.addCard("Bear Cub", p);
        var opposing = t.addCard("Silvercoat Lion", q);
        var host = t.addCardToZone(spell, p, ZoneType.Hand);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
        t.finishSpyAction(game);
        arcadeState(doors, spell, "before", game, p, bear, opposing);
        if (!t.cast(host, p, spell.equals("Giant Growth") ? a -> a.getTargets().add(bear) : null)) throw new AssertionError(spell);
        t.finishSpyAction(game);
        arcadeState(doors, spell, "cast", game, p, bear, opposing);
        if (doors == 3 && spell.equals("Grizzly Bears")) {
            room.lockRoom(p, forge.card.CardStateName.LeftSplit);
            t.finishSpyAction(game);
            arcadeState(doors, spell, "locked", game, p, bear, opposing);
        }
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack(); t.finishSpyAction(game);
            arcadeState(doors, spell, game.getStack().isEmpty() ? "done" : "trigger", game, p, bear, opposing);
        }
    }

    private static void repeated(CastingTrace t, String interruption) {
        Game game = t.initAndCreateGame();
        Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
        t.addCard("Gremlin Tamer",p);
        t.addCard("Secret Arcade",p);
        t.addCard("Night of Souls' Betrayal",p);
        var island = t.addCard("Island",p);
        t.finishSpyAction(game);
        game.getAction().moveToPlay(t.addCardToZone("Sterling Grove",p,ZoneType.Hand),null,forge.game.ability.AbilityKey.newMap());
        t.finishSpyAction(game);
        int n = 0;
        while (!game.isGameOver() && !game.getStack().isEmpty() && n < 110) {
            if (n == 30) {
                if (interruption.equals("loss")) p.loseLife(1, false, false, null);
                if (interruption.equals("gain")) p.gainLife(1, null, null);
                if (interruption.equals("mana")) {
                    SpellAbility mana = island.getManaAbilities().get(0);
                    mana.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(mana, null)) throw new AssertionError(interruption);
                }
                if (interruption.equals("counter")) {
                    var ability = game.getStack().peekAbility();
                    if (!t.cast(t.addCardToZone("Stifle",p,ZoneType.Hand),p,a -> a.getTargets().add(ability))) throw new AssertionError(interruption);
                }
            }
            game.getStack().resolveStack();
            t.finishSpyAction(game);
            n++;
        }
        System.out.printf("TRACE arcade-loop-%s|%d|%b|%d|%d%n",interruption,n,game.isGameOver(),p.getLife(),game.getStack().size());
    }

    private static void rancorState(String mode, String step, Game game, Player p) {
        String zone = "-";
        for (ZoneType z : new ZoneType[]{ZoneType.Hand, ZoneType.Battlefield, ZoneType.Graveyard, ZoneType.Exile, ZoneType.Stack}) {
            if (game.getCardsIn(z).stream().anyMatch(c -> c.getName().equals("Rancor"))) zone = z.name();
        }
        var bear = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Bear Cub")).findFirst();
        System.out.printf("TRACE rancor-%s-%s|%s|%d|%d|%b%n", mode,step,zone,game.getStack().size(),
                bear.map(Card::getNetPower).orElse(0),bear.map(c -> c.hasKeyword(Keyword.TRAMPLE)).orElse(false));
    }

    private static void rancor(CastingTrace t, String mode) {
        Game game = t.initAndCreateGame();
        Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0);
        t.addCard("Forest",p); t.addCard("Mountain",q); t.addCard("Island",q);
        Card bear=t.addCard("Bear Cub",p);
        Card aura=t.addCardToZone("Rancor",p,ZoneType.Hand), bolt=t.addCardToZone("Lightning Bolt",q,ZoneType.Hand);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1,p); t.finishSpyAction(game);
        if (!t.cast(aura,p,a -> a.getTargets().add(bear))) throw new AssertionError(mode);
        if (!mode.equals("fizzle")) t.finishStack(game);
        rancorState(mode,"aura",game,p);
        if (!t.cast(bolt,q,a -> a.getTargets().add(bear))) throw new AssertionError(mode);
        game.getStack().resolveStack(); t.finishSpyAction(game);
        rancorState(mode,"bolt",game,p);
        if (mode.equals("exiled")) {
            Card dead = p.getCardsIn(ZoneType.Graveyard).stream().filter(c -> c.getName().equals("Rancor")).findFirst().orElseThrow();
            game.getAction().exile(dead,null,forge.game.ability.AbilityKey.newMap()); t.finishSpyAction(game);
        }
        if (mode.equals("stifle")) {
            var pending=game.getStack().peekAbility();
            if (!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,a -> a.getTargets().add(pending))) throw new AssertionError(mode);
        }
        t.finishStack(game);
        rancorState(mode,"done",game,p);
    }

    static void run(CastingTrace t) {
        for (String mode : new String[]{"single", "double", "stifle", "miss"}) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(20, null); q.setLife(20, null);
            t.addCard("Forest", p); t.addCard("Island", q);
            Card target = t.addCard("Worship", p), other = t.addCard("Worship", q);
            Card grove = t.addCard("Sterling Grove", p);
            if (mode.equals("double")) t.addCard("Sterling Grove", p);
            t.addCardToZone("Forest", p, ZoneType.Library);
            if (!mode.equals("miss")) t.addCardToZone("Underworld Dreams", p, ZoneType.Library);
            t.addCardToZone("Forest", p, ZoneType.Library);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.finishSpyAction(game);
            SpellAbility tutor = grove.getSpellAbilities().stream()
                    .filter(a -> a.isActivatedAbility() && a.getApi() == ApiType.ChangeZone).findFirst().orElseThrow();
            tutor.setActivatingPlayer(p);
            if (mode.equals("single") || mode.equals("miss")) {
                for (Player active : new Player[]{p, q}) {
                    for (PhaseType phase : new PhaseType[]{PhaseType.MAIN1, PhaseType.MAIN2, PhaseType.END_OF_TURN}) {
                        game.getPhaseHandler().devModeSet(phase, active);
                        boolean wanted = ((PlayerControllerAi)p.getController()).getAi().canPlaySa(tutor) == AiPlayDecision.WillPlay;
                        System.out.printf("TRACE grove-%s-ai-%b-%s|%b%n", mode, active == p, phase.name(), wanted);
                    }
                }
            }
            game.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            trace(mode, "before", game, p, target, other);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(tutor, null)) throw new AssertionError(mode);
            t.finishSpyAction(game);
            trace(mode, "paid", game, p, target, other);
            if (mode.equals("stifle")) {
                var onStack = game.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Stifle", q, ZoneType.Hand), q, a -> a.getTargets().add(onStack))) throw new AssertionError(mode);
                trace(mode, "answered", game, p, target, other);
            }
            t.finishStack(game);
            trace(mode, "resolved", game, p, target, other);
        }
        for (int doors = 0; doors <= 3; doors++) {
            for (String spell : new String[]{"Grizzly Bears", "Worship", "Giant Growth"}) doors(t, doors, spell);
        }
        for (String mode : new String[]{"none", "loss", "gain", "mana", "counter"}) repeated(t, mode);
        for (String mode : new String[]{"return", "exiled", "stifle", "fizzle"}) rancor(t, mode);
    }
}
