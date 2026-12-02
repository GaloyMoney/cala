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
    Classify, Fail, Fatal, IntoLanes, LaneProfile, Lift, NoLanes, Rejection, ResultExt,
    UnmappedInto,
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
