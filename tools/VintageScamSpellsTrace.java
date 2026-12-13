package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.card.ICardFace;
import forge.game.Game;
import forge.game.GameObject;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.spellability.AbilitySub;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Predicate;
import java.util.stream.Collectors;

public final class VintageScamSpellsTrace extends SimulationTest {
    private Game fixture(String[] lands, List<String> topFirst) {
        Game game = initAndCreateGame();
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        one.setTeam(0);
        two.setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, one);
        for (String land : lands) addCard(land, one);
        for (String card : topFirst.reversed()) {
            game.getAction().moveToLibrary(addCardToZone(card, one, ZoneType.Library), 0, null);
        }
        for (int i = 0; i < 8; i++) addCardToZone("Island", two, ZoneType.Library);
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) { }
    }

    private static void drain(Game game) {
        while (!game.getStack().isEmpty() && !game.isGameOver()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private SpellAbility hand(Player caster, String name) {
        return addCardToZone(name, caster, ZoneType.Hand).getFirstSpellAbility();
    }

    private static void announce(Player player, SpellAbility ability) {
        ability.setActivatingPlayer(player);
        finish(player.getGame());
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, cast -> { })) {
            throw new AssertionError("Could not cast " + ability);
        }
        finish(player.getGame());
    }

    private static String handNames(Player player) {
        return player.getCardsIn(ZoneType.Hand).stream().map(Card::getName).collect(Collectors.joining(","));
    }

    private void consultation(String name, String chosen, List<String> topFirst) {
        Game game = fixture(new String[]{"Swamp"}, topFirst);
        Player one = game.getPlayers().getFirst();
        SpellAbility spell = hand(one, "Demonic Consultation");
        var picker = new PlayerControllerAi(game, one, one.getLobbyPlayer()) {
            @Override
            public String chooseCardName(SpellAbility spell, Predicate<ICardFace> filter, String valid, String message) {
                return chosen;
            }
        };
        one.runWithController(() -> {
            announce(one, spell);
            drain(game);
        }, picker);
        String hand = name.equals("found") ? handNames(one) : Integer.toString(one.getCardsIn(ZoneType.Hand).size());
        System.out.printf("TRACE scam-spells|consult-%s|%s|%d|%d%n", name, hand,
                one.getCardsIn(ZoneType.Exile).size(), one.getCardsIn(ZoneType.Library).size());
    }

    private void oracle() {
        Game game = fixture(new String[]{"Swamp", "Island", "Island"}, java.util.Collections.nCopies(12, "Island"));
        Player one = game.getPlayers().getFirst();
        hand(one, "Demonic Consultation");
        SpellAbility oracle = hand(one, "Thassa's Oracle");
        SpellAbility setup = ConsultationWin.sureCast(one, List.of(oracle));
        if (setup == null) throw new AssertionError("missing Oracle setup");
        announce(one, setup);
        game.getStack().resolveStack();
        finish(game);
        SpellAbility response = ConsultationWin.response(one);
        if (response == null) throw new AssertionError("missing Consultation response");
        announce(one, response);
        drain(game);
        System.out.printf("TRACE scam-spells|consult-oracle|%b|%d%n", one.hasWon(), one.getCardsIn(ZoneType.Exile).size());
    }

    private void defaultName() {
        Game game = fixture(new String[]{"Swamp"}, List.of("Swamp", "Swamp", "Swamp", "Swamp", "Swamp", "Swamp", "Hill Giant"));
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        addCardToZone("Hill Giant", two, ZoneType.Hand);
        announce(one, hand(one, "Demonic Consultation"));
        drain(game);
        System.out.printf("TRACE scam-spells|consult-default|%s%n", handNames(one));
    }

    private static PlayerControllerAi commandPicker(Player caster, int[] modes, GameObject[] targets, String land) {
        return new PlayerControllerAi(caster.getGame(), caster, caster.getLobbyPlayer()) {
            @Override
            public List<AbilitySub> chooseModeForAbility(SpellAbility spell, List<AbilitySub> options,
                    int minimum, int maximum, boolean repeat) {
                List<AbilitySub> result = new ArrayList<>();
                ApiType[] apis = {ApiType.Mill, ApiType.Destroy, ApiType.Pump, ApiType.LoseLife};
                for (int i = 0; i < modes.length; i++) {
                    ApiType api = apis[modes[i]];
                    AbilitySub mode = options.stream().filter(option -> option.getApi() == api).findFirst().orElseThrow();
                    mode.setActivatingPlayer(caster);
                    mode.resetTargets();
                    mode.getTargets().add(targets[i]);
                    result.add(mode);
                }
                return result;
            }

            @Override
            public Card chooseSingleCardForZoneChange(ZoneType destination, List<ZoneType> origin,
                    SpellAbility spell, CardCollection cards, DelayedReveal reveal, String prompt,
                    boolean optional, Player decider) {
                if (land != null && destination == ZoneType.Hand && origin.contains(ZoneType.Graveyard)) {
                    return cards.stream().filter(card -> card.getName().equals(land)).findFirst().orElseThrow();
                }
                return super.chooseSingleCardForZoneChange(destination, origin, spell, cards, reveal, prompt,
                        optional, decider);
            }
        };
    }

    private void millDrain() {
        Game game = fixture(new String[]{"Swamp", "Forest"}, List.of("Wasteland", "Grizzly Bears", "Plains", "Island"));
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        addCardToZone("Forest", one, ZoneType.Graveyard);
        SpellAbility spell = hand(one, "Witherbloom Command");
        one.runWithController(() -> {
            announce(one, spell);
            drain(game);
        }, commandPicker(one, new int[]{0, 3}, new GameObject[]{one, two}, "Wasteland"));
        System.out.printf("TRACE scam-spells|command-mill-drain|%s|%d|%d|%d%n",
                handNames(one), one.getLife(), two.getLife(), one.getCardsIn(ZoneType.Library).size());
    }

    private void destroyPump() {
        Game game = fixture(new String[]{"Swamp", "Forest"}, java.util.Collections.nCopies(5, "Forest"));
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card stone = addCard("Mind Stone", two), giant = addCard("Hill Giant", two);
        SpellAbility spell = hand(one, "Witherbloom Command");
        one.runWithController(() -> {
            announce(one, spell);
            drain(game);
        }, commandPicker(one, new int[]{1, 2}, new GameObject[]{stone, giant}, null));
        System.out.printf("TRACE scam-spells|command-destroy-pump|%s|%d|%d%n",
                two.getCardsIn(ZoneType.Graveyard).getFirst().getName(), giant.getNetPower(), giant.getNetToughness());
    }

    private void partial() {
        Game game = fixture(new String[]{"Swamp", "Forest"}, java.util.Collections.nCopies(5, "Forest"));
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card stone = addCard("Mind Stone", two);
        addCardToZone("Wasteland", one, ZoneType.Graveyard);
        SpellAbility spell = hand(one, "Witherbloom Command");
        one.runWithController(() -> {
            announce(one, spell);
            game.getAction().exile(stone, null, null);
            finish(game);
            drain(game);
        }, commandPicker(one, new int[]{0, 1}, new GameObject[]{two, stone}, "Wasteland"));
        System.out.printf("TRACE scam-spells|command-partial|%s|%d%n", handNames(one), two.getCardsIn(ZoneType.Library).size());
    }

    private void protectedMillTarget() {
        Game game = fixture(new String[]{"Swamp", "Forest"}, java.util.Collections.nCopies(5, "Forest"));
        Player one = game.getPlayers().getFirst(), two = game.getPlayers().getLast();
        Card stone = addCard("Mind Stone", one);
        addCards("Plains", 3, two);
        addCardToZone("Wasteland", one, ZoneType.Graveyard);
        SpellAbility spell = hand(one, "Witherbloom Command");
        one.runWithController(() -> {
            announce(one, spell);
            announce(two, hand(two, "Teferi's Protection"));
            drain(game);
        }, commandPicker(one, new int[]{0, 1}, new GameObject[]{two, stone}, "Wasteland"));
        System.out.printf("TRACE scam-spells|command-protected-mill|%s|%d%n",
                handNames(one), two.getCardsIn(ZoneType.Library).size());
    }

    public static void main(String[] args) {
        try {
            VintageScamSpellsTrace trace = new VintageScamSpellsTrace();
            trace.initializeModel();
            trace.consultation("found", "Forest", List.of("Forest", "Swamp", "Plains", "Island", "Mountain",
                    "Grizzly Bears", "Hill Giant", "Forest", "Island"));
            trace.consultation("short", "Forest", java.util.Collections.nCopies(4, "Forest"));
            trace.consultation("absent", "Mountain", java.util.Collections.nCopies(8, "Forest"));
            trace.defaultName();
            trace.oracle();
            trace.millDrain();
            trace.destroyPump();
            trace.partial();
            trace.protectedMillTarget();
            System.exit(0);
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
    }
}
