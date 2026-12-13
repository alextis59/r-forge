package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class PriorityChoiceTrace {
    private static void duplicates(CastingTrace t) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), other = g.getPlayers().get(0);
        Card first = t.addCard("Prodigal Sorcerer", p);
        Card second = t.addCard("Prodigal Sorcerer", p);
        var a = first.getSpellAbilities().get(first.getSpellAbilities().size() - 1);
        var b = second.getSpellAbilities().get(second.getSpellAbilities().size() - 1);
        var pickerDefault = forge.localinstance.properties.ForgePreferences.FPref.MATCH_AI_FLAT_MONTE_CARLO.getDefault();
        System.out.println("TRACE mc-match-default|" + pickerDefault);
        for (String mode : List.of("unset", "same", "other")) {
            a.resetTargets();
            b.resetTargets();
            if (!mode.equals("unset")) {
                a.getTargets().add(other);
                b.getTargets().add(mode.equals("same") ? other : p);
            }
            var kept = forge.ai.simulation.FlatMonteCarloPicker.dedupePlays(List.of(b,a));
            System.out.printf("TRACE mc-copies-%s|%d|%b%n", mode, kept.size(), kept.get(0) == b);
        }
    }
    private static void land(CastingTrace t, int islands, String spell, boolean reverse, boolean search) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(0); q.setTeam(1); p.setLife(20, null); q.setLife(20, null);
        g.AI_FLAT_MONTE_CARLO = search;
        t.addCards("Island", islands, p);
        for (String land : reverse ? List.of("Island", "Tranquil Cove") : List.of("Tranquil Cove", "Island")) {
            t.addCardToZone(land, p, ZoneType.Hand);
        }
        t.addCardToZone(spell, p, ZoneType.Hand);
        for (int i=0; i<10; i++) {
            t.addCardToZone("Island", p, ZoneType.Library);
            t.addCardToZone("Mountain", q, ZoneType.Library);
        }
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        t.finishSpyAction(g);
        var chosen = ((PlayerControllerAi)p.getController()).chooseSpellAbilityToPlay();
        System.out.printf("TRACE land-choice-%d-%b-%b|%s%n", islands, reverse, search, chosen.get(0).getHostCard().getName());
    }

    private static void portal(CastingTrace t, String mode) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(0); q.setTeam(1); p.setLife(20,null); q.setLife(20,null);
        t.addCards("Island", 8, p);
        if (!mode.equals("empty")) {
            for (int i=0; i<(mode.equals("weighted") ? 1 : 3); i++) t.addCardToZone("Air Elemental", p, ZoneType.Library);
            t.addCardToZone("Grizzly Bears", p, ZoneType.Hand);
        }
        g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
        var spell = t.addCardToZone("Belbe's Portal", p, ZoneType.Hand);
        if (!t.cast(spell, p, null)) throw new AssertionError(mode);
        t.finishStack(g);
        Card host = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Belbe's Portal")).findFirst().orElseThrow();
        String type = host.getChosenType();
        if (mode.equals("choose") || mode.equals("removed")) t.addCardToZone("Air Elemental", p, ZoneType.Hand);
        var sa = host.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.ChangeZone).findFirst().orElseThrow();
        sa.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(sa, a->{})) throw new AssertionError(mode);
        t.finishSpyAction(g);
        if (mode.equals("removed")) g.getAction().moveToHand(host,null);
        t.finishStack(g);
        String creature = p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isCreature).map(Card::getName).findFirst().orElse("none");
        System.out.printf("TRACE portal-%s|%s|%s|%d%n",mode,type,creature,p.getCardsIn(ZoneType.Hand).size());
    }

    private static void tapTarget(CastingTrace t, String mode) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(0); q.setTeam(1); p.setLife(20,null); q.setLife(20,null);
        Card host = t.addCard("Puppet Strings",p);
        t.addCards("Island",2,p);
        if (mode.equals("blocker")) t.addCard("Grizzly Bears",p).setSickness(false);
        if (!mode.equals("own-only")) {
            t.addCard("Grizzly Bears",q).setSickness(false);
            Card big = t.addCard("Air Elemental",q);
            big.setSickness(false);
            big.setTapped(mode.equals("already-tapped"));
        }
        Player active = mode.equals("defend") ? q : p;
        PhaseType phase = List.of("blocker","before","defend").contains(mode) ? PhaseType.MAIN1 : PhaseType.MAIN2;
        g.getPhaseHandler().devModeSet(phase, active); t.finishSpyAction(g);
        var sa = host.getSpellAbilities().stream().filter(a -> a.getApi()==ApiType.TapOrUntap).findFirst().orElseThrow();
        sa.setActivatingPlayer(p);
        var decision = SpellApiToAi.Converter.get(sa).canPlayWithSubs(p, sa);
        Card target = decision.willingToPlay() ? sa.getTargets().getFirstTargetedCard() : null;
        System.out.printf("TRACE mind-target-%s|%s%n",mode,target==null ? "none" : target.getName());
    }

    private static void discardTarget(CastingTrace t, String mode) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
        p.setTeam(0); q.setTeam(1); p.setLife(20,null); q.setLife(20,null);
        Card host=t.addCard("Mind Over Matter",p);
        t.addCard("Grizzly Bears",q);
        int lands = mode.equals("spare-land") ? 6 : mode.equals("two-lands") ? 5 : 2;
        t.addCards("Island",lands,p);
        List<String> hand = switch(mode) {
            case "held-spell" -> List.of("Stroke of Genius");
            case "too-few-lands", "spare-land" -> List.of("Plains");
            case "two-lands" -> List.of("Forest","Plains");
            case "flashback" -> List.of("Deep Analysis");
            case "full-hand" -> java.util.Collections.nCopies(8,"Grizzly Bears");
            default -> List.of();
        };
        for (String n:hand) t.addCardToZone(n,p,ZoneType.Hand);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN2,p); t.finishSpyAction(g);
        var sa=host.getSpellAbilities().stream().filter(a->a.getApi()==ApiType.TapOrUntap).findFirst().orElseThrow();
        sa.setActivatingPlayer(p);
        boolean willing=SpellApiToAi.Converter.get(sa).canPlayWithSubs(p,sa).willingToPlay();
        System.out.printf("TRACE mind-discard-%s|%b%n",mode,willing);
    }

    private static void lethalAttack(CastingTrace t, String mode) {
        Game g = t.initAndCreateGame();
        Player defender = g.getPlayers().get(1), attacker = g.getPlayers().get(0);
        defender.setTeam(0); attacker.setTeam(1);
        defender.setLife(3, null); attacker.setLife(20, null);
        g.AI_FLAT_MONTE_CARLO = true;
        t.addCards("Swamp", mode.equals("short-mana") ? 1 : 2, defender);
        t.addCardToZone("Doom Blade", defender, ZoneType.Hand);
        String attackerName = switch (mode) {
            case "flying" -> "Air Elemental";
            case "black" -> "Black Knight";
            default -> "Hill Giant";
        };
        if (mode.equals("black")) defender.setLife(2, null);
        if (mode.equals("flying")) t.addCard("Grizzly Bears", defender);
        Card body = t.addCard(attackerName, attacker);
        body.setSickness(false);
        for (int i = 0; i < 10; i++) {
            t.addCardToZone("Swamp", defender, ZoneType.Library);
            t.addCardToZone("Mountain", attacker, ZoneType.Library);
        }
        g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS, attacker);
        var combat = new forge.game.combat.Combat(attacker);
        combat.addAttacker(body, defender);
        g.getPhaseHandler().setCombat(combat);
        t.finishSpyAction(g);
        var chosen = ((PlayerControllerAi)defender.getController()).chooseSpellAbilityToPlay();
        var play = chosen == null || chosen.isEmpty() ? null : chosen.get(0);
        System.out.printf("TRACE lethal-attack-%s|%s|%s%n", mode,
            play == null ? "pass" : play.getHostCard().getName(),
            play == null ? "none" : play.getTargets().getFirstTargetedCard().getName());
    }

    private static void pumpFights(CastingTrace t, String mode) {
        Game g = t.initAndCreateGame();
        Player ai = g.getPlayers().get(1), other = g.getPlayers().get(0);
        ai.setTeam(0); other.setTeam(1); ai.setLife(20,null); other.setLife(20,null);
        t.addCard("Forest",ai);
        var growth = t.addCardToZone("Giant Growth",ai,ZoneType.Hand).getFirstSpellAbility();
        growth.setActivatingPlayer(ai);
        boolean onAttack = mode.equals("unblocked") || mode.equals("one-unblocked");
        Player active = onAttack ? ai : other;
        Player defender = onAttack ? other : ai;
        g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_BLOCKERS,active);
        var combat = new forge.game.combat.Combat(active);
        int fights = mode.equals("both-win") || mode.equals("mixed") || mode.equals("one-unblocked") ? 2 : 1;
        for (int i=0; i<fights; i++) {
            String mine = mode.equals("first-strike") ? "Knight of Meadowgrain" :
                mode.equals("trade") || mode.equals("mixed") && i==1 ? "Grizzly Bears" : "Craw Wurm";
            Card body = t.addCard(onAttack ? mine : "Grizzly Bears",active);
            body.setSickness(false);
            combat.addAttacker(body,defender);
            if (mode.equals("no-blocker") || mode.equals("unblocked") || mode.equals("one-unblocked") && i==1) continue;
            Card block = t.addCard(onAttack ? "Grizzly Bears" : mine,defender);
            block.setSickness(false);
            combat.addBlocker(body,block);
            combat.setBlocked(body,true);
        }
        g.getPhaseHandler().setCombat(combat);
        t.finishSpyAction(g);
        boolean needless = forge.ai.simulation.FlatMonteCarloPicker.needlessTrick(ai,growth);
        System.out.printf("TRACE defense-pump-%s|%b%n",mode,needless);
    }

    static void run(CastingTrace t) {
        duplicates(t);
        for (boolean search : List.of(false,true)) for (boolean reverse : List.of(false,true)) {
            land(t,1,"Coral Merfolk",reverse,search);
            land(t,2,"Air Elemental",reverse,search);
        }
        for (String mode : List.of("empty","weighted","unavailable","choose","removed")) portal(t,mode);
        for (String mode : List.of("empty","held-spell","too-few-lands","spare-land","two-lands","flashback","full-hand")) discardTarget(t,mode);
        for (String mode : List.of("blocker","before","defend","after","already-tapped","own-only")) tapTarget(t,mode);
        for (String mode : List.of("giant","flying","black","short-mana")) lethalAttack(t,mode);
        for (String mode : List.of("wins","trade","first-strike","unblocked","no-blocker","both-win","mixed","one-unblocked")) pumpFights(t,mode);
    }
}
