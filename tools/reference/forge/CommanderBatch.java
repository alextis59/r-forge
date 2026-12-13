import com.google.gson.*;
import forge.GuiDesktop;
import forge.StaticData;
import forge.deck.*;
import forge.game.*;
import forge.game.player.RegisteredPlayer;
import forge.gui.GuiBase;
import forge.item.PaperCard;
import forge.model.FModel;
import forge.player.GamePlayerUtil;
import forge.util.MyRandom;
import java.nio.file.*;
import java.util.*;

// Narrow adapter to the pinned Forge distribution. Game rules and all in-game
// decisions belong to Forge. The parent process enforces a wall clock per game.
class CommanderBatch {
  static void emit(String event, Object value) {
    System.out.println("MW_EVENT " + event + " " + new Gson().toJson(value));
    System.out.flush();
  }

  static void add(CardPool pool, String name, int quantity, Set<String> missing) {
    PaperCard card = StaticData.instance().getCommonCards().getCard(name);
    if (card == null && name.contains(" // ")) {
      // Forge names transforming cards by their front face.
      String[] faces = name.split(" // ", 2);
      card = StaticData.instance().getCommonCards().getCard(faces[0]);
      if (card != null
          && (card.getOtherFace() == null || !faces[1].equals(card.getOtherFace().getName())))
        card = null;
    }
    if (card == null || card.getRules().isUnsupported()) missing.add(name);
    else pool.add(card, quantity);
  }

  static void run(JsonObject input) {
    GuiBase.setInterface(new GuiDesktop());
    FModel.initialize(null, null);
    List<Deck> decks = new ArrayList<>();
    Set<String> missing = new TreeSet<>();
    for (JsonElement participant : input.getAsJsonArray("decks")) {
      JsonObject spec = participant.getAsJsonObject();
      Deck deck = new Deck("Deck " + (decks.size() + 1));
      add(deck.getOrCreate(DeckSection.Commander), spec.get("commander").getAsString(), 1, missing);
      for (Map.Entry<String, JsonElement> entry : spec.getAsJsonObject("library").entrySet()) {
        add(deck.getMain(), entry.getKey(), entry.getValue().getAsInt(), missing);
      }
      decks.add(deck);
    }
    if (!missing.isEmpty()) {
      emit("unsupported", missing);
      return;
    }
    for (Deck deck : decks) {
      String problem = DeckFormat.Commander.getDeckConformanceProblem(deck);
      if (problem != null) {
        emit("invalid", deck.getName() + ": " + problem);
        return;
      }
    }
    for (int i = input.get("offset").getAsInt(); i < input.get("games").getAsInt(); i++) {
      long seed = input.get("seed").getAsLong() + i;
      emit("start", i);
      MyRandom.setRandom(new Random(seed));
      List<RegisteredPlayer> players = new ArrayList<>();
      for (int seat = 0; seat < decks.size(); seat++) {
        int index = (seat + i) % decks.size();
        RegisteredPlayer player = RegisteredPlayer.forCommander(new Deck(decks.get(index)));
        player.setPlayer(GamePlayerUtil.createAiPlayer("Deck " + (index + 1), seat, "Default"));
        players.add(player);
      }
      GameRules rules = new GameRules(GameType.Commander);
      rules.setAppliedVariants(EnumSet.of(GameType.Commander));
      Match match = new Match(rules, players, "Magic World");
      Game game = match.createGame();
      game.setNoGUIUser();
      match.startGame(game);
      GameOutcome outcome = game.getOutcome();
      if (outcome == null) throw new IllegalStateException("Missing game outcome");
      Map<String, Object> record = new LinkedHashMap<>();
      record.put("index", i);
      record.put("status", outcome.isDraw() ? "draw" : "win");
      if (!outcome.isDraw()) {
        int seat = players.indexOf(outcome.getWinningPlayer());
        if (seat < 0) throw new IllegalStateException("Unknown winning player");
        record.put("winner", (seat + i) % decks.size());
      }
      record.put("turns", outcome.getLastTurnNumber());
      record.put("outcomes", outcome.getOutcomeStrings());
      emit("result", record);
      game.clearCaches();
    }
    emit("finished", true);
  }

  public static void main(String[] args) throws Exception {
    try {
      run(JsonParser.parseString(Files.readString(Path.of(args[0]))).getAsJsonObject());
    } catch (Throwable failure) {
      failure.printStackTrace(System.err);
      emit("failure", failure.getClass().getSimpleName());
      System.exit(1);
    }
    System.exit(0);
  }
}
