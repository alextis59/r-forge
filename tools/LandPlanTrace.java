package forge.ai.simulation;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;

import java.util.ArrayList;
import java.util.List;

public final class LandPlanTrace extends SimulationTest {
    private Game position(String mode) {
        Game g = initAndCreateGame();
        Player p = g.getPlayers().get(1);
        addCard("Forest", p);
        addCard("Thespian's Stage", p);
        Card depths = addCard("Dark Depths", p);
        depths.setCounters(forge.game.card.CounterType.getType("ICE"), 10);
        if (mode.equals("already-funded")) addCard("Swamp", p);
        addCardToZone("Crop Rotation", p, ZoneType.Hand);
        addCardToZone("Forest", p, ZoneType.Library);
        if (!mode.equals("no-urborg"))
            addCardToZone("Urborg, Tomb of Yawgmoth", p, ZoneType.Library);
        addCardToZone("Swamp", p, ZoneType.Library);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
        g.getAction().checkStateEffects(true);
        return g;
    }

    private List<String> plan(Game g) {
        Player p = g.getPlayers().get(1);
        SpellAbilityPicker picker = new SpellAbilityPicker(p);
        var first = picker.chooseSpellAbilityToPlay(null);
        var decisions = new ArrayList<String>();
        if (first != null) {
            for (var d : picker.getPlan().getDecisions()) {
                String target =
                        d.targets != null && d.targets.toString().contains("Dark Depths")
                                ? "Dark Depths"
                                : "";
                decisions.add(
                        d.saRef.toString().replace('\n', ' ').replace("\r", "")
                                + "/"
                                + (d.choices == null ? "" : String.join(",", d.choices))
                                + "/"
                                + target);
            }
        }
        return decisions;
    }

    private void utilityLand() {
        Game g = initAndCreateGame();
        Player p = g.getPlayers().get(1), other = g.getPlayers().get(0);
        other.setLife(20, null);
        for (String name : List.of("Forest", "Breeding Pool", "Mana Confluence", "Mutavault"))
            addCard(name, other);
        addCard("Strip Mine", p);
        g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_BLOCKERS, p);
        g.getAction().checkStateEffects(true);
        var decision = new SpellAbilityPicker(p).chooseSpellAbilityToPlay(null);
        System.out.printf(
                "TRACE utility-land|%s|%s%n",
                decision.toString(), decision.getTargetCard().getName());
    }

    private void tectonicEdge() {
        Game g = initAndCreateGame();
        Player p = g.getPlayers().get(1), other = g.getPlayers().get(0);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        Card edge = addCard("Tectonic Edge",p), payer = addCard("Forest",p);
        Card target = addCard("Tranquil Cove",other);
        addCards("Forest",2,other);
        var ability = edge.getSpellAbilities().stream().filter(a -> a.getApi()==forge.game.ability.ApiType.Destroy).findFirst().orElseThrow();
        ability.setActivatingPlayer(p);
        g.getAction().checkStateEffects(true);
        System.out.printf("TRACE tectonic-three|%b|%b%n",ability.canPlay(),payer.isTapped());
        Card fourth = addCard("Forest",other);
        g.getAction().checkStateEffects(true);
        System.out.printf("TRACE tectonic-four|%b|%b%n",ability.canPlay(),payer.isTapped());
        if (!((forge.ai.PlayerControllerAi)p.getController()).playWithRollback(ability,a -> a.getTargets().add(target))) throw new AssertionError("Tectonic Edge cost");
        g.getAction().moveToHand(fourth,null);
        System.out.printf("TRACE tectonic-paid|%d|%b|%d%n",g.getStack().size(),payer.isTapped(),p.getCardsIn(ZoneType.Graveyard).size());
        g.getStack().resolveStack();
        g.getAction().checkStateEffects(true);
        System.out.printf("TRACE tectonic-resolved|%d|%s%n",g.getStack().size(),other.getCardsIn(ZoneType.Graveyard).getFirst().getName());
    }

    public void run() {
        utilityLand();
        tectonicEdge();
        for (String land : List.of("Tranquil Cove", "Gaea's Cradle", "Mutavault", "Dark Depths", "Tolarian Academy")) {
            for (int bodies : List.of(0, 2, 3)) {
                Game g = initAndCreateGame();
                Player p = g.getPlayers().get(1), other = g.getPlayers().get(0);
                Card bowl = addCard("Dust Bowl", p);
                addCards("Forest", 5, p);
                addCardToZone("Forest", p, ZoneType.Hand);
                addCards("Forest", 5, other);
                for (int i = 0; i < bodies; i++) addCard("Memnite", other);
                Card target = addCard(land, other);
                if (land.equals("Dark Depths")) target.setCounters(forge.game.card.CounterType.getType("ICE"), 10);
                g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
                g.getAction().checkStateEffects(true);
                var sa = bowl.getSpellAbilities().stream().filter(a -> a.getApi() == forge.game.ability.ApiType.Destroy).findFirst().orElseThrow();
                sa.setActivatingPlayer(p);
                int score = forge.ai.ComputerUtilCard.evaluateLandRemovalPriority(p, target, sa);
                boolean play = forge.ai.SpellApiToAi.Converter.get(sa).canPlayWithSubs(p, sa).willingToPlay();
                System.out.printf("TRACE dust-bowl-%s-%d|%d|%s%n", land, bodies, score, play ? sa.getTargetCard().getName() : "pass");
                if (play) {
                    if (!((forge.ai.PlayerControllerAi)p.getController()).playWithRollback(sa, a -> { a.resetTargets(); a.getTargets().add(target); }))
                        throw new AssertionError("unpayable Dust Bowl activation");
                    g.getStack().resolveStack();
                    g.getAction().checkStateEffects(true);
                    System.out.printf("TRACE dust-bowl-resolved-%s-%d|%s|%b|%s%n", land, bodies,
                            p.getCardsIn(ZoneType.Graveyard).getFirst().getName(), bowl.isTapped(),
                            other.getCardsIn(ZoneType.Graveyard).getFirst().getName());
                }
            }
        }
        for (String mode : List.of("tutor", "already-funded", "no-urborg")) {
            System.out.printf(
                    "TRACE land-plan-%s|%s%n", mode, String.join("|", plan(position(mode))));
        }
    }

    public void benchmark() {
        Game g = position("tutor");
        var expected = plan(g);
        if (expected.size() != 2
                || !expected.get(0).contains("Forest,Urborg, Tomb of Yawgmoth")
                || !expected.get(1).endsWith("/Dark Depths")) throw new AssertionError(expected);
        for (int round = -1; round < 7; round++) {
            long start = System.nanoTime();
            for (int i = 0; i < 100; i++)
                if (!plan(g).equals(expected)) throw new AssertionError("different land plan");
            if (round >= 0) System.out.println("BENCH " + (System.nanoTime() - start));
        }
    }
}
