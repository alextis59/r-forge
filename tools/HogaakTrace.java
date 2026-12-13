package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.ComputerUtilMana;
import forge.ai.PlayerControllerAi;
import forge.card.mana.ManaCost;
import forge.card.mana.ManaCostShard;
import forge.game.Game;
import forge.game.GameActionUtil;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.card.CardCollectionView;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.Map;

public final class HogaakTrace extends SimulationTest {
    private static final String HOGAAK = "Hogaak, Arisen Necropolis";

    private Game fixture(int graveyard, String... creatures) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().getFirst();
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
        addCards("Forest", 4, player);
        addCards("Swamp", 3, player);
        for (String creature : creatures) addCard(creature, player).setSickness(true);
        for (int i = 0; i < graveyard; i++) addCardToZone("Forest", player, ZoneType.Graveyard);
        return game;
    }

    private static boolean canPay(Player player, SpellAbility ability) {
        ability.setActivatingPlayer(player);
        return ComputerUtilMana.canPayManaCost(ability, player, 0, false);
    }

    private static void cast(Player player, SpellAbility ability) {
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, cast -> {})) {
            throw new AssertionError("Unable to play " + ability);
        }
        Game game = player.getGame();
        game.getAction().checkStateEffects(true);
        game.getStack().resolveStack();
        game.getAction().checkStateEffects(true);
    }

    private static void report(String name, Player player) {
        var board = player.getCardsIn(ZoneType.Battlefield);
        boolean cast = board.stream().anyMatch(card -> card.getName().equals(HOGAAK));
        long lands = board.stream().filter(card -> card.isLand() && card.isTapped()).count();
        long creatures = board.stream().filter(card -> card.isCreature() && card.isTapped()).count();
        System.out.printf("TRACE hogaak|%s|%b|%d|%d|%d|%d%n", name, cast, lands, creatures,
            player.getCardsIn(ZoneType.Graveyard).size(), player.getCardsIn(ZoneType.Exile).size());
    }

    private void fromHand(String name, boolean legal, int graveyard, String... creatures) {
        Game game = fixture(graveyard, creatures);
        Player player = game.getPlayers().getFirst();
        Card host = addCardToZone(HOGAAK, player, ZoneType.Hand);
        game.getAction().checkStateEffects(true);
        SpellAbility spell = host.getFirstSpellAbility();
        if (canPay(player, spell) != legal) throw new AssertionError("Unexpected payment result for " + name);
        if (legal) cast(player, spell);
        report(name, player);
    }

    private void manaCreatures() {
        Game game = fixture(5, "Llanowar Elves", "Elvish Mystic");
        Player player = game.getPlayers().getFirst();
        Card host = addCardToZone(HOGAAK, player, ZoneType.Hand);
        game.getAction().checkStateEffects(true);
        SpellAbility spell = host.getFirstSpellAbility();
        System.out.printf("DIVERGENCE hogaak|default-mana-creatures|%b%n", canPay(player, spell));
        PlayerControllerAi selector = new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public Map<Card, ManaCostShard> chooseCardsForConvokeOrImprovise(SpellAbility spell,
                    ManaCost cost, CardCollectionView untapped, boolean artifacts, boolean creatures,
                    Integer maxReduction) {
                return ComputerUtilMana.getConvokeOrImproviseFromList(cost, new ArrayList<>(untapped), artifacts, creatures);
            }
        };
        player.runWithController(() -> cast(player, spell), selector);
        report("mana-creatures", player);
    }

    private void graveyard() {
        Game game = fixture(4, "Grizzly Bears", "Gravecrawler");
        Player player = game.getPlayers().getFirst();
        Card host = addCardToZone(HOGAAK, player, ZoneType.Graveyard);
        game.getAction().checkStateEffects(true);
        SpellAbility spell = GameActionUtil.getAlternativeCosts(host.getFirstSpellAbility(), player, false)
            .stream().filter(SpellAbility::canPlay).findFirst().orElseThrow();
        PlayerControllerAi selector = new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public CardCollectionView chooseCardsToDelve(int generic, CardCollection grave) {
                // A payment preview may run before the actual cast moves the spell onto the stack.
                grave.removeIf(card -> card.getId() == host.getId());
                return super.chooseCardsToDelve(generic, grave);
            }
        };
        player.runWithController(() -> {
            if (canPay(player, spell)) throw new AssertionError("The casting card cannot pay for itself");
            report("graveyard-low", player);
            addCardToZone("Forest", player, ZoneType.Graveyard);
            cast(player, spell);
            report("graveyard", player);
        }, selector);
    }

    private void free() {
        Game game = fixture(0);
        Player player = game.getPlayers().getFirst();
        addCard("Omniscience", player);
        Card host = addCardToZone(HOGAAK, player, ZoneType.Hand);
        game.getAction().checkStateEffects(true);
        SpellAbility free = GameActionUtil.getAlternativeCosts(host.getFirstSpellAbility(), player, false)
            .stream().filter(spell -> spell.getPayCosts().getTotalMana().isZero()).findFirst().orElseThrow();
        cast(player, free);
        report("free", player);
    }

    private void floating() {
        Game game = fixture(5, "Grizzly Bears", "Gravecrawler");
        Player player = game.getPlayers().getFirst();
        Card swamp = player.getCardsIn(ZoneType.Battlefield).stream()
            .filter(card -> card.getName().equals("Swamp")).findFirst().orElseThrow();
        SpellAbility mana = swamp.getManaAbilities().getFirst();
        mana.setActivatingPlayer(player);
        if (!ComputerUtil.playNoStack(player, mana, game, false)) throw new AssertionError("Swamp could not produce mana");
        Card host = addCardToZone(HOGAAK, player, ZoneType.Hand);
        cast(player, host.getFirstSpellAbility());
        if (player.getManaPool().totalMana() != 1) throw new AssertionError("Expected the black mana to remain floating");
        report("interactive", player);
    }

    public static void main(String[] args) {
        try {
            HogaakTrace trace = new HogaakTrace();
            trace.initializeModel();
            trace.fromHand("mana-only", false, 5);
            trace.fromHand("wrong-color", false, 5, "Grizzly Bears", "Ornithopter");
            trace.fromHand("hand", true, 5, "Grizzly Bears", "Gravecrawler");
            trace.fromHand("generic-convoke", true, 4, "Grizzly Bears", "Gravecrawler", "Ornithopter");
            trace.manaCreatures();
            trace.graveyard();
            trace.free();
            trace.floating();
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
