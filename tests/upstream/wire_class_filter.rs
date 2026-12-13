//! Ports of Forge's wire class name allowlist tests.
use forge_native::netplay::class_filter::is_allowed;

#[test]
fn testAllowsMeasuredWireTraffic() {
    for name in [
        "forge.game.card.CardView",
        "forge.gamemodes.net.event.LoginEvent",
        "forge.trackable.TrackableProperty",
        "forge.item.PaperCard$PaperCardFlags",
        "java.util.ArrayList",
        "java.util.HashMap",
        "java.util.EnumMap",
        "java.util.EnumSet$SerializationProxy",
        "java.util.Collections$UnmodifiableSet",
        "java.util.concurrent.ConcurrentHashMap$Segment",
        "java.util.concurrent.locks.ReentrantLock$NonfairSync",
        "java.lang.Integer",
        "java.lang.Number",
        "java.lang.Enum",
        "java.lang.String$CaseInsensitiveComparator",
        "com.google.common.collect.HashMultimap",
        "com.google.common.collect.ImmutableSet$SerializedForm",
        "[B",
        "[I",
        "[Ljava.lang.Object;",
        "[Ljava.util.concurrent.ConcurrentHashMap$Segment;",
        "java.lang.invoke.SerializedLambda",
    ] {
        assert!(is_allowed(Some(name)), "{name} was measured on the wire");
    }
}

#[test]
fn testRejectsEverythingElse() {
    for name in [
        Some("org.apache.commons.collections.functors.InvokerTransformer"),
        Some("org.apache.commons.collections4.functors.InvokerTransformer"),
        Some("org.apache.commons.beanutils.BeanComparator"),
        Some("org.codehaus.groovy.runtime.ConvertedClosure"),
        Some("com.sun.rowset.JdbcRowSetImpl"),
        Some("org.springframework.beans.factory.ObjectFactory"),
        Some("com.mchange.v2.c3p0.PoolBackedDataSource"),
        Some("bsh.Interpreter"),
        Some("com.thoughtworks.xstream.XStream"),
        Some("java.lang.reflect.Proxy"),
        Some("java.lang.reflect.annotation.AnnotationInvocationHandler"),
        Some("java.lang.Runtime"),
        Some("java.lang.ProcessBuilder"),
        Some("javax.management.BadAttributeValueExpException"),
        Some("javax.naming.InitialContext"),
        Some("sun.reflect.annotation.AnnotationInvocationHandler"),
        Some("java.rmi.registry.Registry"),
        Some("java.net.URL"),
        Some("[Lorg.apache.commons.collections.Transformer;"),
        Some("[[Ljavax.management.BadAttributeValueExpException;"),
        Some("[Ljava.lang.reflect.Proxy;"),
        Some("evil.forge.Gadget"),
        Some("notjava.util.ArrayList"),
        Some("forgery.Gadget"),
        None,
        Some(""),
    ] {
        assert!(!is_allowed(name), "{name:?} must be rejected");
    }
}
