package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.AbilityFactory;
import forge.game.ability.AbilityUtils;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.card.CardCollectionView;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.player.PlayerActionConfirmMode;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

import java.util.List;
import java.util.Map;
import java.util.stream.Collectors;

public final class SeekTrace extends SimulationTest {
    private Game fixture(String land, int lands, boolean treasure, String... library) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1);
        player.setTeam(1);
        game.getPlayers().get(0).setTeam(0);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
        for (String name : library) addCardToZone(name, player, ZoneType.Library);
        for (int i = 0; i < lands; i++) addCard(land, player);
        if (treasure) {
            Card host = createCard("Mountain", player);
            SpellAbility token = AbilityFactory.getAbility("DB$ Token | TokenScript$ c_a_treasure_sac", host);
            token.setActivatingPlayer(player);
            AbilityUtils.resolve(token);
        }
        finish(game);
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private void cast(Player player, String name, Player opponent) {
        SpellAbility spell = addCardToZone(name, player, ZoneType.Hand).getFirstSpellAbility();
        spell.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(spell, opponent == null ? null : sa -> {
            sa.resetTargets();
            sa.getTargets().add(opponent);
        })) throw new AssertionError("Could not cast " + name);
        resolve(player.getGame());
    }

    private static String names(CardCollectionView cards) {
        return cards.stream().map(Card::getName).collect(Collectors.joining(","));
    }

    private static void trace(String label, Player player) {
        System.out.printf("TRACE seek|%s|%s|%s|%b%n", label, names(player.getCardsIn(ZoneType.Hand)),
                names(player.getCardsIn(ZoneType.Library)), player.isUnlimitedHandSize());
    }

    private void piratesLanding(boolean paid, boolean pirate) {
        Game game = fixture("Mountain", paid ? 0 : 1, paid,
                pirate ? new String[] {"Island", "Goblin Trailblazer", "Swamp"} : new String[] {"Island", "Swamp"});
        Player player = game.getPlayers().get(1);
        cast(player, "Pirate's Landing", null);
        trace("pirates-landing-" + paid + "-" + pirate, player);
    }

    private void chooseDiscard(Player chooser, Player victim, boolean revealed) {
        chooser.dangerouslySetController(new PlayerControllerAi(chooser.getGame(), chooser, chooser.getLobbyPlayer()) {
            @Override
            public CardCollection chooseCardsToDiscardFrom(Player discarder, SpellAbility sa,
                    CardCollection valid, int min, int max, CardCollectionView visible) {
                if (discarder != victim || min != 1 || max != 1 || !names(visible).equals("Island,Shock")
                        || !names(valid).equals(revealed ? "Shock" : "Island,Shock")) {
                    throw new AssertionError("Wrong discard choice " + valid + " / " + visible);
                }
                return new CardCollection(valid.get(0));
            }
        });
    }

    private void devour(boolean paid, boolean nonland) {
        Game game = fixture("Swamp", paid ? 0 : 1, paid);
        Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
        addCardToZone("Island", other, ZoneType.Hand);
        if (nonland) addCardToZone("Shock", other, ZoneType.Hand);
        chooseDiscard(paid ? player : other, other, paid);
        cast(player, "Devour Intellect", other);
        System.out.printf("TRACE seek|devour-%b-%b|%s|%s%n", paid, nonland,
                names(other.getCardsIn(ZoneType.Hand)), names(other.getCardsIn(ZoneType.Graveyard)));
    }

    private void bounty(boolean land) {
        Game game = fixture("Island", 3, false,
                land ? new String[] {"Shock", "Island", "Grizzly Bears"} : new String[] {"Shock", "Island"});
        Player player = game.getPlayers().get(1);
        if (land) addCardToZone("Forest", player, ZoneType.Hand);
        cast(player, "Bounty of the Deep", null);
        trace("bounty-" + land, player);
    }

    private void returnToLibrary(boolean seek) {
        Game game = fixture("Island", seek ? 2 : 4, false, "Shock", "Island", "Grizzly Bears", "Forest");
        Player player = game.getPlayers().get(1);
        addCardToZone("Mountain", player, ZoneType.Hand);
        List<String> expected = seek ? List.of("Grizzly Bears", "Mountain", "Shock")
                : List.of("Grizzly Bears", "Island", "Mountain", "Shock");
        player.dangerouslySetController(new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public Card chooseSingleCardForZoneChange(ZoneType destination, List<ZoneType> origin,
                    SpellAbility spell, CardCollection cards, DelayedReveal reveal, String prompt,
                    boolean optional, Player decider) {
                if (destination != ZoneType.Library || !origin.equals(List.of(ZoneType.Hand))
                        || !cards.stream().map(Card::getName).sorted().toList().equals(expected)) {
                    throw new AssertionError("Wrong candidates to put on the bottom: " + cards);
                }
                return cards.stream().filter(card -> card.getName().equals("Shock")).findFirst().orElseThrow();
            }
        });
        cast(player, seek ? "Seek New Knowledge" : "Amass the Components", null);
        trace(seek ? "knowledge" : "amass", player);
    }

    private void fortunes(boolean redraw) {
        Game game = fixture("Island", 3, false, "Shock", "Grizzly Bears");
        Player player = game.getPlayers().get(1);
        for (int i = 0; i < 7; i++) addCardToZone("Forest", player, ZoneType.Hand);
        player.dangerouslySetController(new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public boolean confirmAction(SpellAbility spell, PlayerActionConfirmMode mode, String message,
                    List<String> options, Card shown, Map<String, Object> params) {
                var remembered = AbilityUtils.getDefinedCards(spell.getHostCard(), "Remembered", spell);
                if (mode != PlayerActionConfirmMode.ChangeZoneGeneral || !"Remembered".equals(spell.getParam("Defined"))
                        || !names(remembered).equals("Shock,Grizzly Bears")) {
                    throw new AssertionError("Wrong return choice: " + remembered);
                }
                return redraw;
            }
        });
        cast(player, "Choice of Fortunes", null);
        var hand = player.getCardsIn(ZoneType.Hand);
        String sought = hand.stream().map(Card::getName).filter(name -> !name.equals("Forest"))
                .sorted().collect(Collectors.joining(","));
        System.out.printf("TRACE seek|fortunes-%b|%d|%s|%b%n", redraw, hand.size(), sought, player.isUnlimitedHandSize());
    }

    private void activatedSeek(boolean gate) {
        Game game = gate ? fixture("Mountain", 4, false, "Island", "Shock")
                : fixture("Plains", 4, false, "Island", "Rescue Skiff", "Forest");
        Player player = game.getPlayers().get(1);
        Card host = gate ? player.playLand(addCardToZone("Gate to Tumbledown", player, ZoneType.Hand), null)
                : addCard("Stoic Star-Captain", player);
        finish(game);
        if (gate && !host.isTapped()) throw new AssertionError("Gate entered untapped");
        host.setTapped(false);
        SpellAbility seek = host.getSpellAbilities().stream().filter(sa -> sa.getApi() == ApiType.Seek)
                .findFirst().orElseThrow();
        seek.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(seek, null)) {
            throw new AssertionError("Could not activate " + host);
        }
        resolve(game);
        if (gate && !host.isTapped()) throw new AssertionError("Gate activation did not tap it");
        player.getCardsIn(ZoneType.Battlefield).forEach(card -> card.setTapped(false));
        if (seek.canPlay()) throw new AssertionError(host + " activated twice");
        trace(gate ? "gate" : "exhaust", player);
    }

    private void vexyr(boolean success) {
        Game game = fixture("Island", 3, false, success ? new String[] {"Shock", "Island"} : new String[0]);
        Player player = game.getPlayers().get(1);
        addCard("Vexyr, Ich-Tekik's Heir", player);
        finish(game);
        cast(player, "Bounty of the Deep", null);
        var golems = player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(card -> card.isToken() && card.getType().hasSubtype("Golem")).toList();
        int expected = success ? 1 : 0;
        if (golems.size() != expected || golems.stream().anyMatch(card -> card.getNetPower() != 3
                || card.getNetToughness() != 3 || !card.getType().hasSubtype("Phyrexian")
                || !card.isArtifact() || !card.hasKeyword(forge.game.keyword.Keyword.VIGILANCE))) {
            throw new AssertionError("Wrong Golem tokens: " + golems);
        }
        System.out.printf("TRACE seek|vexyr-%d|%d|%d%n", expected, player.getCardsIn(ZoneType.Hand).size(), golems.size());
    }

    public static void main(String[] args) {
        var test = new SeekTrace();
        test.initializeModel();
        test.piratesLanding(false, true);
        test.piratesLanding(true, true);
        test.piratesLanding(true, false);
        test.devour(false, true);
        test.devour(true, true);
        test.devour(true, false);
        test.bounty(false);
        test.bounty(true);
        test.returnToLibrary(true);
        test.returnToLibrary(false);
        test.fortunes(false);
        test.fortunes(true);
        test.vexyr(true);
        test.vexyr(false);
        test.activatedSeek(true);
        test.activatedSeek(false);
    }
}
