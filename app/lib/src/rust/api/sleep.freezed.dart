// GENERATED CODE - DO NOT MODIFY BY HAND
// coverage:ignore-file
// ignore_for_file: type=lint, type=warning, deprecated_member_use, deprecated_member_use_from_same_package
// ignore_for_file: unused_element, deprecated_member_use, deprecated_member_use_from_same_package, use_function_type_syntax_for_parameters, unnecessary_const, avoid_init_to_null, invalid_override_different_default_values_named, prefer_expression_function_bodies, annotate_overrides, invalid_annotation_target, unnecessary_question_mark

part of 'sleep.dart';

// **************************************************************************
// FreezedGenerator
// **************************************************************************

// GENERATED CODE - DO NOT MODIFY BY HAND
// dart format off
T _$identity<T>(T value) => value;
/// @nodoc
mixin _$SleepAfterDto {





@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is SleepAfterDto);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'SleepAfterDto()';
}


}

/// @nodoc
class $SleepAfterDtoCopyWith<$Res>  {
$SleepAfterDtoCopyWith(SleepAfterDto _, $Res Function(SleepAfterDto) __);
}


/// Adds pattern-matching-related methods to [SleepAfterDto].
extension SleepAfterDtoPatterns on SleepAfterDto {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( SleepAfterDto_Minutes value)?  minutes,TResult Function( SleepAfterDto_EndOfSong value)?  endOfSong,TResult Function( SleepAfterDto_Songs value)?  songs,required TResult orElse(),}){
final _that = this;
switch (_that) {
case SleepAfterDto_Minutes() when minutes != null:
return minutes(_that);case SleepAfterDto_EndOfSong() when endOfSong != null:
return endOfSong(_that);case SleepAfterDto_Songs() when songs != null:
return songs(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( SleepAfterDto_Minutes value)  minutes,required TResult Function( SleepAfterDto_EndOfSong value)  endOfSong,required TResult Function( SleepAfterDto_Songs value)  songs,}){
final _that = this;
switch (_that) {
case SleepAfterDto_Minutes():
return minutes(_that);case SleepAfterDto_EndOfSong():
return endOfSong(_that);case SleepAfterDto_Songs():
return songs(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( SleepAfterDto_Minutes value)?  minutes,TResult? Function( SleepAfterDto_EndOfSong value)?  endOfSong,TResult? Function( SleepAfterDto_Songs value)?  songs,}){
final _that = this;
switch (_that) {
case SleepAfterDto_Minutes() when minutes != null:
return minutes(_that);case SleepAfterDto_EndOfSong() when endOfSong != null:
return endOfSong(_that);case SleepAfterDto_Songs() when songs != null:
return songs(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( int field0)?  minutes,TResult Function()?  endOfSong,TResult Function( int field0)?  songs,required TResult orElse(),}) {final _that = this;
switch (_that) {
case SleepAfterDto_Minutes() when minutes != null:
return minutes(_that.field0);case SleepAfterDto_EndOfSong() when endOfSong != null:
return endOfSong();case SleepAfterDto_Songs() when songs != null:
return songs(_that.field0);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( int field0)  minutes,required TResult Function()  endOfSong,required TResult Function( int field0)  songs,}) {final _that = this;
switch (_that) {
case SleepAfterDto_Minutes():
return minutes(_that.field0);case SleepAfterDto_EndOfSong():
return endOfSong();case SleepAfterDto_Songs():
return songs(_that.field0);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( int field0)?  minutes,TResult? Function()?  endOfSong,TResult? Function( int field0)?  songs,}) {final _that = this;
switch (_that) {
case SleepAfterDto_Minutes() when minutes != null:
return minutes(_that.field0);case SleepAfterDto_EndOfSong() when endOfSong != null:
return endOfSong();case SleepAfterDto_Songs() when songs != null:
return songs(_that.field0);case _:
  return null;

}
}

}

/// @nodoc


class SleepAfterDto_Minutes extends SleepAfterDto {
  const SleepAfterDto_Minutes(this.field0): super._();
  

 final  int field0;

/// Create a copy of SleepAfterDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$SleepAfterDto_MinutesCopyWith<SleepAfterDto_Minutes> get copyWith => _$SleepAfterDto_MinutesCopyWithImpl<SleepAfterDto_Minutes>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is SleepAfterDto_Minutes&&(identical(other.field0, field0) || other.field0 == field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,field0);
}

@override
String toString() {
    return 'SleepAfterDto.minutes(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $SleepAfterDto_MinutesCopyWith<$Res> implements $SleepAfterDtoCopyWith<$Res> {
  factory $SleepAfterDto_MinutesCopyWith(SleepAfterDto_Minutes value, $Res Function(SleepAfterDto_Minutes) _then) = _$SleepAfterDto_MinutesCopyWithImpl;
@useResult
$Res call({
 int field0
});




}
/// @nodoc
class _$SleepAfterDto_MinutesCopyWithImpl<$Res>
    implements $SleepAfterDto_MinutesCopyWith<$Res> {
  _$SleepAfterDto_MinutesCopyWithImpl(this._self, this._then);

  final SleepAfterDto_Minutes _self;
  final $Res Function(SleepAfterDto_Minutes) _then;

/// Create a copy of SleepAfterDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(SleepAfterDto_Minutes(
null == field0 ? _self.field0 : field0 // ignore: cast_nullable_to_non_nullable
as int,
  ));
}


}

/// @nodoc


class SleepAfterDto_EndOfSong extends SleepAfterDto {
  const SleepAfterDto_EndOfSong(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is SleepAfterDto_EndOfSong);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'SleepAfterDto.endOfSong()';
}


}




/// @nodoc


class SleepAfterDto_Songs extends SleepAfterDto {
  const SleepAfterDto_Songs(this.field0): super._();
  

 final  int field0;

/// Create a copy of SleepAfterDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$SleepAfterDto_SongsCopyWith<SleepAfterDto_Songs> get copyWith => _$SleepAfterDto_SongsCopyWithImpl<SleepAfterDto_Songs>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is SleepAfterDto_Songs&&(identical(other.field0, field0) || other.field0 == field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,field0);
}

@override
String toString() {
    return 'SleepAfterDto.songs(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $SleepAfterDto_SongsCopyWith<$Res> implements $SleepAfterDtoCopyWith<$Res> {
  factory $SleepAfterDto_SongsCopyWith(SleepAfterDto_Songs value, $Res Function(SleepAfterDto_Songs) _then) = _$SleepAfterDto_SongsCopyWithImpl;
@useResult
$Res call({
 int field0
});




}
/// @nodoc
class _$SleepAfterDto_SongsCopyWithImpl<$Res>
    implements $SleepAfterDto_SongsCopyWith<$Res> {
  _$SleepAfterDto_SongsCopyWithImpl(this._self, this._then);

  final SleepAfterDto_Songs _self;
  final $Res Function(SleepAfterDto_Songs) _then;

/// Create a copy of SleepAfterDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(SleepAfterDto_Songs(
null == field0 ? _self.field0 : field0 // ignore: cast_nullable_to_non_nullable
as int,
  ));
}


}

// dart format on
