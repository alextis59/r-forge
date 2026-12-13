package forge.gamemodes.net;

import com.google.common.collect.HashMultiset;
import forge.game.card.CardView;
import forge.game.card.CounterCustomType;
import forge.game.card.CounterEnumType;
import forge.game.card.CounterKeywordType;
import forge.game.card.CounterType;
import forge.game.keyword.DefaultKeywordView;
import forge.game.keyword.Keyword;
import forge.game.keyword.KeywordCollectionView;
import forge.game.player.PlayerView;
import forge.gamemodes.net.event.GuiGameEvent;
import forge.trackable.TrackableCollection;
import forge.trackable.TrackableProperty;
import forge.trackable.TrackableTypes;
import forge.trackable.Tracker;
import io.netty.buffer.Unpooled;
import io.netty.buffer.UnpooledByteBufAllocator;
import io.netty.channel.embedded.EmbeddedChannel;
import io.netty.handler.codec.serialization.ClassResolvers;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.Serializable;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;

public final class ObjectStreamInterop {
    private static HashMap<String, Object> sample() {
        var graph = new HashMap<String, Object>();
        graph.put("list", new ArrayList<>(List.of(1, 2, 3)));
        graph.put("text", "hello");
        return graph;
    }

    private static Object[] shared() {
        var list = new ArrayList<>(Arrays.asList("label", true, -8L, null));
        return new Object[]{sample(), list, list, new int[]{Integer.MIN_VALUE, 2},
                new byte[]{0, 42, -1}, Long.MAX_VALUE, new Object[]{"child", list}};
    }

    private static Object[] confirmArguments() {
        String prompt = ProtocolMethod.confirm.name();
        return new Object[]{null, prompt, "Choose one", true,
                new ArrayList<>(List.of("Alpha", prompt, "Omega"))};
    }

    private static HashMultiset<CounterType> counters() {
        var counts = HashMultiset.<CounterType>create();
        counts.add(CounterEnumType.P1P1, 2);
        counts.add(new CounterCustomType("fixture counter"));
        counts.add(new CounterKeywordType(new DefaultKeywordView("Flying", Keyword.FLYING,
                "Flying", "fixture reminder")), 3);
        return counts;
    }

    private static KeywordCollectionView keywords() {
        return new KeywordCollectionView(List.of(
                new DefaultKeywordView("first", Keyword.FLYING, "First fixture entry", "reminder A"),
                new DefaultKeywordView("other", Keyword.VIGILANCE, "Other fixture entry", "reminder B"),
                new DefaultKeywordView("second", Keyword.FLYING, "Second fixture entry", "reminder C")));
    }

    private static byte[] encode(Object value) throws Exception {
        var bytes = new ByteArrayOutputStream();
        try (var stream = new CObjectOutputStream(bytes, false, null, -1, false)) {
            stream.writeObject(value);
        }
        return bytes.toByteArray();
    }

    private static Object decode(byte[] bytes) throws Exception {
        try (var stream = new CObjectInputStream(new ByteArrayInputStream(bytes),
                ClassResolvers.cacheDisabled(null), null)) {
            return stream.readObject();
        }
    }

    private static byte[] encodeGui(GuiGameEvent event) throws Exception {
        return encodeGui(event, new CompatibleObjectEncoder(null));
    }

    private static byte[] encodeGui(GuiGameEvent event, CompatibleObjectEncoder encoder) throws Exception {
        var buffer = encoder.encodeToBuf(event, UnpooledByteBufAllocator.DEFAULT);
        try {
            byte[] data = new byte[buffer.readableBytes()];
            buffer.readBytes(data);
            return data;
        } finally {
            buffer.release();
        }
    }

    private static GuiGameEvent decodeGui(byte[] frame, ProtocolMethod method) {
        var channel = new EmbeddedChannel(new CompatibleObjectDecoder(
                16 * 1024 * 1024, ClassResolvers.cacheDisabled(null)));
        try {
            channel.writeInbound(Unpooled.wrappedBuffer(frame));
            GuiGameEvent event = channel.readInbound();
            if (event == null || event.getMethod() != method) {
                throw new AssertionError("incorrect GUI envelope");
            }
            return event;
        } finally {
            channel.finishAndReleaseAll();
        }
    }

    private static void verifyShared(Object graph, Object[] expected) {
        if (!(graph instanceof Object[] values) || !Arrays.deepEquals(values, expected)
                || values[1] != values[2] || values[1] != ((Object[]) values[6])[1]) {
            throw new AssertionError("incorrect object stream or shared identity");
        }
    }

    private static void verifyArguments(Object[] values) {
        if (!Arrays.deepEquals(values, confirmArguments())
                || values[1] != ((List<?>) values[4]).get(1)) {
            throw new AssertionError("incorrect GUI arguments or shared identity");
        }
    }

    private static void writeFrames(Path directory) throws Exception {
        Files.createDirectories(directory);
        Files.write(directory.resolve("shared.stream"), encode(shared()));
        Files.write(directory.resolve("counters.stream"), encode(counters()));
        Files.write(directory.resolve("keywords.stream"), encode(keywords()));
        var cycle = new ArrayList<>();
        cycle.add(cycle);
        Files.write(directory.resolve("cyclic.stream"), encode(cycle));
        var inline = new GuiGameEvent(ProtocolMethod.confirm, confirmArguments());
        Files.write(directory.resolve("inline.wire"), encodeGui(inline));
        Files.write(directory.resolve("deferred.wire"),
                encodeGui(inline.withEncodedObjects(encode(confirmArguments()))));
        writeViews(directory);
    }

    private static void verifyFrames(Path directory) throws Exception {
        verifyShared(decode(Files.readAllBytes(directory.resolve("shared.stream"))), shared());
        var counterData = decode(Files.readAllBytes(directory.resolve("counters.stream")));
        if (!counters().equals(counterData) || !counters().toString().equals(counterData.toString())) {
            throw new AssertionError("incorrect counter identities, multiplicities or iteration order");
        }
        var keywordData = decode(Files.readAllBytes(directory.resolve("keywords.stream")));
        var expectedKeywords = keywords();
        if (!(keywordData instanceof KeywordCollectionView decodedKeywords)
                || !expectedKeywords.equals(decodedKeywords)
                || !List.copyOf(expectedKeywords.getValues(Keyword.FLYING))
                        .equals(List.copyOf(decodedKeywords.getValues(Keyword.FLYING)))) {
            throw new AssertionError("incorrect keyword groups or order within a group");
        }
        var cycle = decode(Files.readAllBytes(directory.resolve("cyclic.stream")));
        if (!(cycle instanceof List<?> list) || list.size() != 1 || list.get(0) != list) {
            throw new AssertionError("incorrect circular list reference");
        }
        verifyArguments(decodeGui(Files.readAllBytes(directory.resolve("inline.wire")), ProtocolMethod.confirm).getObjects());
        byte[] extras = decodeGui(Files.readAllBytes(directory.resolve("deferred.wire")), ProtocolMethod.confirm).getEncodedObjects();
        verifyArguments((Object[]) decode(extras));
        System.out.println("Java decoded the Rust object graphs and both GUI envelopes with shared and cyclic references.");
        System.out.println("Java verified the Rust-encoded counter multiset.");
        System.out.println("Java verified the Rust-encoded keyword groups and their member order.");
        verifyViews(directory);
    }

    private static void writeViews(Path directory) throws Exception {
        var host = new Tracker();
        var encoder = new CompatibleObjectEncoder(null);
        encoder.setTracker(host);
        encoder.setConsumerId(0);

        var card = new CardView(7, host);
        card.set(TrackableProperty.Name, "Fixture card");
        card.getCurrentState().set(TrackableProperty.Name, "Fixture card");
        card.getCurrentState().set(TrackableProperty.ImageKey, "fixture-image");
        host.putObj(TrackableTypes.CardViewType, 7, card);
        Files.write(directory.resolve("full-card.wire"),
                encodeGui(new GuiGameEvent(ProtocolMethod.setCard, card), encoder));

        var first = new PlayerView(1, host);
        first.set(TrackableProperty.Name, "Fixture player");
        var second = new PlayerView(2, host);
        second.set(TrackableProperty.Name, "Second player");
        var players = new TrackableCollection<>(List.of(first, second));
        Files.write(directory.resolve("full-players.wire"),
                encodeGui(new GuiGameEvent(ProtocolMethod.openView, players), encoder));
    }

    private static void verifyViews(Path directory) throws Exception {
        var cardMessage = decodeGui(Files.readAllBytes(directory.resolve("full-card.wire")), ProtocolMethod.setCard);
        if (cardMessage.getObjects().length != 1
                || !(cardMessage.getObjects()[0] instanceof CardView card)
                || card.getId() != 7 || !card.getName().equals("Fixture card")
                || card.getCurrentState().getCard() != card
                || !card.getCurrentState().getTrackableImageKey().equals("fixture-image")) {
            throw new AssertionError("incorrect full card view or card state owner");
        }
        var playerMessage = decodeGui(Files.readAllBytes(directory.resolve("full-players.wire")), ProtocolMethod.openView);
        if (playerMessage.getObjects().length != 1
                || !(playerMessage.getObjects()[0] instanceof TrackableCollection<?> players)
                || players.size() != 2
                || !(players.get(0) instanceof PlayerView first) || first.getId() != 1
                || !(players.get(1) instanceof PlayerView second) || second.getId() != 2
                || !first.getName().equals("Fixture player") || !second.getName().equals("Second player")) {
            throw new AssertionError("incorrect full player views");
        }
        System.out.println("Java decoded the Rust card state and both full player views.");
    }

    /** Inert serializable handler used only to exercise the proxy rejection path. */
    private static final class EmptyHandler implements InvocationHandler, Serializable {
        private static final long serialVersionUID = 1L;
        @Override
        public Object invoke(Object proxy, Method method, Object[] args) {
            return null;
        }
    }

    private static void writeFixtures(Path directory) throws Exception {
        Files.createDirectories(directory);
        Files.write(directory.resolve("allowed.stream"), encode(sample()));
        var nested = new HashMap<String, Object>();
        nested.put("innocuous", "text");
        nested.put("payload", new File("not-on-the-wire"));
        Files.write(directory.resolve("nested-file.stream"), encode(nested));
        var proxy = Proxy.newProxyInstance(ObjectStreamInterop.class.getClassLoader(),
                new Class<?>[]{Runnable.class}, new EmptyHandler());
        Files.write(directory.resolve("proxy.stream"), encode(proxy));
        var deep = new ArrayList<>();
        var current = deep;
        for (int i = 0; i < 150; i++) {
            var next = new ArrayList<>();
            current.add(next);
            current = next;
        }
        Files.write(directory.resolve("depth.stream"), encode(deep));
    }

    private static void bench() throws Exception {
        Object[] input = shared();
        for (int round = -2; round < 7; round++) {
            long start = System.nanoTime();
            for (int i = 0; i < 1000; i++) {
                verifyShared(decode(encode(input)), input);
            }
            long elapsed = System.nanoTime() - start;
            if (round >= 0) System.out.println("BENCH " + elapsed);
        }
    }

    public static void main(String[] args) throws Exception {
        switch (args[0]) {
            case "fixtures" -> writeFixtures(Path.of(args[1]));
            case "write" -> writeFrames(Path.of(args[1]));
            case "verify" -> verifyFrames(Path.of(args[1]));
            case "bench" -> bench();
            default -> throw new IllegalArgumentException(args[0]);
        }
    }
}
