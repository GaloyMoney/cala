//! Contracts for the errlanes conversions that `?` and `.lift()` go through.
//! errlanes 0.24 has none, and Creusot treats a call to an external function
//! without a contract as impossible. These are assumed, not proved against the
//! errlanes source; they are what errlanes would ship if it carried contracts.

use core::convert::Infallible;

use creusot_std::{
    macros::{ensures, extern_spec},
    std::ops::FnExt,
};
use errlanes::{
    Classify, Denied, Fail, Fatal, Fault, IntoLanes, LaneProfile, Lift, NarrowRejectedBy,
    NarrowRejectedLane, NoLanes, Rejection, ResultExt, Transient, UnmappedInto, profile::Profile,
};

extern_spec! {
    // A bare rejection enters the lanes as `Rejected`.
    impl<R: Rejection> Classify for R {
        #[ensures(result == Fail::Rejected(self))]
        fn classify(self) -> Fail<R, NoLanes>;
    }

    impl<W: Classify> IntoLanes for W {
        #[ensures(W::classify.postcondition((self,), result))]
        fn into_lanes(self) -> Fail<W::Rejected, W::Lanes>;
    }

    // A total `From` counts as a strict lift.
    impl<X: Rejection, P: From<X>> Lift<X> for P {
        #[ensures(exists<p: P> P::from.postcondition((x,), p) && result == Ok(p))]
        fn lift(x: X) -> Result<P, Infallible>;
    }

    // `?` into a `Fail`: a rejection stays in the `Rejected` lane, lifted.
    impl<W: IntoLanes, D: Lift<W::Rejected, Unmapped = Infallible>, M: LaneProfile> From<W>
        for Fail<D, M>
    where
        W::Shape: errlanes::kind::IntoFail,
        <W::Lanes as LaneProfile>::Denied: Into<M::Denied>,
        <W::Lanes as LaneProfile>::Transient: Into<M::Transient>,
        <W::Lanes as LaneProfile>::Fatal: Into<M::Fatal>,
    {
        #[ensures(exists<f: Fail<W::Rejected, W::Lanes>>
            W::into_lanes.postcondition((w,), f)
            && match f {
                Fail::Rejected(r) => exists<d: D>
                    D::lift.postcondition((r,), Ok(d)) && result == Fail::Rejected(d),
                Fail::Denied(_) => exists<x: M::Denied> result == Fail::Denied(x),
                Fail::Transient(_) => exists<x: M::Transient> result == Fail::Transient(x),
                Fail::Fatal(_) => exists<x: M::Fatal> result == Fail::Fatal(x),
            })]
        fn from(w: W) -> Fail<D, M>;
    }
}

extern_spec! {
    // `.lift()`: a mapped rejection stays `Rejected`, an unmapped one becomes
    // `Fatal`, and a fault never becomes a rejection.
    impl<T, E> ResultExt<T, E> for Result<T, E> {
        #[ensures(match self {
            Ok(t) => result == Ok(t),
            Err(e) => exists<f: Fail<E::Rejected, E::Lanes>>
                E::into_lanes.postcondition((e,), f)
                && match f {
                    Fail::Rejected(r) => exists<l: Result<P, P::Unmapped>>
                        P::lift.postcondition((r,), l)
                        && match l {
                            Ok(p) => result == Err(Fail::Rejected(p)),
                            Err(_) => match result {
                                Err(Fail::Fatal(_)) => true,
                                _ => false,
                            },
                        },
                    _ => match result {
                        Ok(_) | Err(Fail::Rejected(_)) => false,
                        _ => true,
                    },
                },
        })]
        fn lift<P>(self) -> Result<T, Fail<P, <E::Lanes as LaneProfile>::WithFatal>>
        where
            E: IntoLanes,
            E::Rejected: Rejection,
            P: Rejection + Lift<E::Rejected>,
            <E::Lanes as LaneProfile>::Fatal: Into<Fatal>,
            P::Unmapped: UnmappedInto<Fatal>;
    }
}

// ── Lane preservation ───────────────────────────────────────────────────
// These speak only about which lane a value is in, never about the payload
// of a fault (`Denied`, `Transient` and `Fatal` have private fields).

extern_spec! {
    // The lane payloads enter their own lane.
    impl IntoLanes for Fatal {
        #[ensures(result == Fail::Fatal(self))]
        fn into_lanes(self) -> Fail<Infallible, Profile<false, false, true>>;
    }

    impl IntoLanes for Transient {
        #[ensures(result == Fail::Transient(self))]
        fn into_lanes(self) -> Fail<Infallible, Profile<false, true, false>>;
    }

    impl IntoLanes for Denied {
        #[ensures(result == Fail::Denied(self))]
        fn into_lanes(self) -> Fail<Infallible, Profile<true, false, false>>;
    }

    // A fault keeps its lane when it becomes a `Fail`.
    impl<L: LaneProfile> IntoLanes for Fault<L> {
        #[ensures(match self {
            Fault::Denied(d) => result == Fail::Denied(d),
            Fault::Transient(t) => result == Fail::Transient(t),
            Fault::Fatal(f) => result == Fail::Fatal(f),
        })]
        fn into_lanes(self) -> Fail<Infallible, L>;
    }

    // `?` into a `Fault`: the lane is kept.
    impl<W: IntoLanes<Rejected = Infallible>, M: LaneProfile> From<W> for Fault<M>
    where
        W::Shape: errlanes::kind::IntoFault,
        <W::Lanes as LaneProfile>::Denied: Into<M::Denied>,
        <W::Lanes as LaneProfile>::Transient: Into<M::Transient>,
        <W::Lanes as LaneProfile>::Fatal: Into<M::Fatal>,
    {
        #[ensures(exists<f: Fail<Infallible, W::Lanes>>
            W::into_lanes.postcondition((w,), f)
            && match f {
                Fail::Rejected(_) => false,
                Fail::Denied(_) => exists<x: M::Denied> result == Fault::Denied(x),
                Fail::Transient(_) => exists<x: M::Transient> result == Fault::Transient(x),
                Fail::Fatal(_) => exists<x: M::Fatal> result == Fault::Fatal(x),
            })]
        fn from(w: W) -> Fault<M>;
    }

    // `narrow_rejected`: a rejection becomes `Fatal`; faults keep their lane.
    impl<T, E> ResultExt<T, E> for Result<T, E> {
        #[ensures(match self {
            Ok(t) => result == Ok(t),
            Err(e) => exists<n: E::Narrowed>
                E::narrow_rejected.postcondition((e,), n) && result == Err(n),
        })]
        fn narrow_rejected(self) -> Result<T, E::Narrowed>
        where
            E: NarrowRejectedLane;
    }

    impl<S: IntoLanes> NarrowRejectedLane for S
    where
        S::Shape: NarrowRejectedBy<S>,
    {
        #[ensures(<S::Shape as NarrowRejectedBy<S>>::narrow.postcondition((self,), result))]
        fn narrow_rejected(self) -> <S::Shape as NarrowRejectedBy<S>>::Narrowed;
    }

    impl<D: Rejection, L: LaneProfile<Fatal = Fatal>> NarrowRejectedBy<Fail<D, L>>
        for errlanes::kind::Fail
    {
        #[ensures(match s {
            Fail::Rejected(_) => exists<x: Fatal> result == Fault::Fatal(x),
            Fail::Denied(d) => result == Fault::Denied(d),
            Fail::Transient(t) => result == Fault::Transient(t),
            Fail::Fatal(f) => result == Fault::Fatal(f),
        })]
        fn narrow(s: Fail<D, L>) -> Fault<L>;
    }

    // A bare rejection narrows to a bare `Fatal`; there is nothing to say
    // about its contents.
    impl<R: Rejection> NarrowRejectedBy<R> for errlanes::kind::Source {
        #[ensures(true)]
        fn narrow(s: R) -> Fatal;
    }
}

// Lane widening through `?`. errlanes generates one impl per pair of
// profiles; only the pairs this spike uses are specified.
macro_rules! profile_inclusion_spec {
    (($sd:literal, $st:literal, $sf:literal) => ($dd:literal, $dt:literal, $df:literal)) => {
        extern_spec! {
            impl<R> From<Fail<R, Profile<$sd, $st, $sf>>> for Fail<R, Profile<$dd, $dt, $df>> {
                #[ensures(match value {
                    Fail::Rejected(r) => result == Fail::Rejected(r),
                    Fail::Denied(_) => match result { Fail::Denied(_) => true, _ => false },
                    Fail::Transient(_) => match result { Fail::Transient(_) => true, _ => false },
                    Fail::Fatal(_) => match result { Fail::Fatal(_) => true, _ => false },
                })]
                fn from(
                    value: Fail<R, Profile<$sd, $st, $sf>>,
                ) -> Fail<R, Profile<$dd, $dt, $df>>;
            }
        }
    };
}
profile_inclusion_spec!((false, false, true) => (false, true, true));
profile_inclusion_spec!((false, false, true) => (true, true, true));
