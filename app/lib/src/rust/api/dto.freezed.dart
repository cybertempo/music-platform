// GENERATED CODE - DO NOT MODIFY BY HAND
// coverage:ignore-file
// ignore_for_file: type=lint, type=warning, deprecated_member_use, deprecated_member_use_from_same_package
// ignore_for_file: unused_element, deprecated_member_use, deprecated_member_use_from_same_package, use_function_type_syntax_for_parameters, unnecessary_const, avoid_init_to_null, invalid_override_different_default_values_named, prefer_expression_function_bodies, annotate_overrides, invalid_annotation_target, unnecessary_question_mark

part of 'dto.dart';

// **************************************************************************
// FreezedGenerator
// **************************************************************************

// GENERATED CODE - DO NOT MODIFY BY HAND
// dart format off
T _$identity<T>(T value) => value;
/// @nodoc
mixin _$EngineEventDto {





@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is EngineEventDto);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'EngineEventDto()';
}


}

/// @nodoc
class $EngineEventDtoCopyWith<$Res>  {
$EngineEventDtoCopyWith(EngineEventDto _, $Res Function(EngineEventDto) __);
}


/// Adds pattern-matching-related methods to [EngineEventDto].
extension EngineEventDtoPatterns on EngineEventDto {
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

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( EngineEventDto_TrackChanged value)?  trackChanged,TResult Function( EngineEventDto_QueueUpdated value)?  queueUpdated,TResult Function( EngineEventDto_PlaybackStateChanged value)?  playbackStateChanged,TResult Function( EngineEventDto_Warning value)?  warning,TResult Function( EngineEventDto_PlaybackFailed value)?  playbackFailed,TResult Function( EngineEventDto_SongSkipped value)?  songSkipped,TResult Function( EngineEventDto_Other value)?  other,TResult Function( EngineEventDto_Lagged value)?  lagged,required TResult orElse(),}){
final _that = this;
switch (_that) {
case EngineEventDto_TrackChanged() when trackChanged != null:
return trackChanged(_that);case EngineEventDto_QueueUpdated() when queueUpdated != null:
return queueUpdated(_that);case EngineEventDto_PlaybackStateChanged() when playbackStateChanged != null:
return playbackStateChanged(_that);case EngineEventDto_Warning() when warning != null:
return warning(_that);case EngineEventDto_PlaybackFailed() when playbackFailed != null:
return playbackFailed(_that);case EngineEventDto_SongSkipped() when songSkipped != null:
return songSkipped(_that);case EngineEventDto_Other() when other != null:
return other(_that);case EngineEventDto_Lagged() when lagged != null:
return lagged(_that);case _:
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

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( EngineEventDto_TrackChanged value)  trackChanged,required TResult Function( EngineEventDto_QueueUpdated value)  queueUpdated,required TResult Function( EngineEventDto_PlaybackStateChanged value)  playbackStateChanged,required TResult Function( EngineEventDto_Warning value)  warning,required TResult Function( EngineEventDto_PlaybackFailed value)  playbackFailed,required TResult Function( EngineEventDto_SongSkipped value)  songSkipped,required TResult Function( EngineEventDto_Other value)  other,required TResult Function( EngineEventDto_Lagged value)  lagged,}){
final _that = this;
switch (_that) {
case EngineEventDto_TrackChanged():
return trackChanged(_that);case EngineEventDto_QueueUpdated():
return queueUpdated(_that);case EngineEventDto_PlaybackStateChanged():
return playbackStateChanged(_that);case EngineEventDto_Warning():
return warning(_that);case EngineEventDto_PlaybackFailed():
return playbackFailed(_that);case EngineEventDto_SongSkipped():
return songSkipped(_that);case EngineEventDto_Other():
return other(_that);case EngineEventDto_Lagged():
return lagged(_that);}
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

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( EngineEventDto_TrackChanged value)?  trackChanged,TResult? Function( EngineEventDto_QueueUpdated value)?  queueUpdated,TResult? Function( EngineEventDto_PlaybackStateChanged value)?  playbackStateChanged,TResult? Function( EngineEventDto_Warning value)?  warning,TResult? Function( EngineEventDto_PlaybackFailed value)?  playbackFailed,TResult? Function( EngineEventDto_SongSkipped value)?  songSkipped,TResult? Function( EngineEventDto_Other value)?  other,TResult? Function( EngineEventDto_Lagged value)?  lagged,}){
final _that = this;
switch (_that) {
case EngineEventDto_TrackChanged() when trackChanged != null:
return trackChanged(_that);case EngineEventDto_QueueUpdated() when queueUpdated != null:
return queueUpdated(_that);case EngineEventDto_PlaybackStateChanged() when playbackStateChanged != null:
return playbackStateChanged(_that);case EngineEventDto_Warning() when warning != null:
return warning(_that);case EngineEventDto_PlaybackFailed() when playbackFailed != null:
return playbackFailed(_that);case EngineEventDto_SongSkipped() when songSkipped != null:
return songSkipped(_that);case EngineEventDto_Other() when other != null:
return other(_that);case EngineEventDto_Lagged() when lagged != null:
return lagged(_that);case _:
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

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( BigInt seq,  String? trackId)?  trackChanged,TResult Function( BigInt seq,  BigInt revision)?  queueUpdated,TResult Function( BigInt seq,  PlaybackStateDto state)?  playbackStateChanged,TResult Function( BigInt seq,  String message)?  warning,TResult Function( BigInt seq,  String trackId,  BridgeError error)?  playbackFailed,TResult Function( BigInt seq,  String trackId,  BridgeError error)?  songSkipped,TResult Function( BigInt seq)?  other,TResult Function( BigInt missed)?  lagged,required TResult orElse(),}) {final _that = this;
switch (_that) {
case EngineEventDto_TrackChanged() when trackChanged != null:
return trackChanged(_that.seq,_that.trackId);case EngineEventDto_QueueUpdated() when queueUpdated != null:
return queueUpdated(_that.seq,_that.revision);case EngineEventDto_PlaybackStateChanged() when playbackStateChanged != null:
return playbackStateChanged(_that.seq,_that.state);case EngineEventDto_Warning() when warning != null:
return warning(_that.seq,_that.message);case EngineEventDto_PlaybackFailed() when playbackFailed != null:
return playbackFailed(_that.seq,_that.trackId,_that.error);case EngineEventDto_SongSkipped() when songSkipped != null:
return songSkipped(_that.seq,_that.trackId,_that.error);case EngineEventDto_Other() when other != null:
return other(_that.seq);case EngineEventDto_Lagged() when lagged != null:
return lagged(_that.missed);case _:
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

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( BigInt seq,  String? trackId)  trackChanged,required TResult Function( BigInt seq,  BigInt revision)  queueUpdated,required TResult Function( BigInt seq,  PlaybackStateDto state)  playbackStateChanged,required TResult Function( BigInt seq,  String message)  warning,required TResult Function( BigInt seq,  String trackId,  BridgeError error)  playbackFailed,required TResult Function( BigInt seq,  String trackId,  BridgeError error)  songSkipped,required TResult Function( BigInt seq)  other,required TResult Function( BigInt missed)  lagged,}) {final _that = this;
switch (_that) {
case EngineEventDto_TrackChanged():
return trackChanged(_that.seq,_that.trackId);case EngineEventDto_QueueUpdated():
return queueUpdated(_that.seq,_that.revision);case EngineEventDto_PlaybackStateChanged():
return playbackStateChanged(_that.seq,_that.state);case EngineEventDto_Warning():
return warning(_that.seq,_that.message);case EngineEventDto_PlaybackFailed():
return playbackFailed(_that.seq,_that.trackId,_that.error);case EngineEventDto_SongSkipped():
return songSkipped(_that.seq,_that.trackId,_that.error);case EngineEventDto_Other():
return other(_that.seq);case EngineEventDto_Lagged():
return lagged(_that.missed);}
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

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( BigInt seq,  String? trackId)?  trackChanged,TResult? Function( BigInt seq,  BigInt revision)?  queueUpdated,TResult? Function( BigInt seq,  PlaybackStateDto state)?  playbackStateChanged,TResult? Function( BigInt seq,  String message)?  warning,TResult? Function( BigInt seq,  String trackId,  BridgeError error)?  playbackFailed,TResult? Function( BigInt seq,  String trackId,  BridgeError error)?  songSkipped,TResult? Function( BigInt seq)?  other,TResult? Function( BigInt missed)?  lagged,}) {final _that = this;
switch (_that) {
case EngineEventDto_TrackChanged() when trackChanged != null:
return trackChanged(_that.seq,_that.trackId);case EngineEventDto_QueueUpdated() when queueUpdated != null:
return queueUpdated(_that.seq,_that.revision);case EngineEventDto_PlaybackStateChanged() when playbackStateChanged != null:
return playbackStateChanged(_that.seq,_that.state);case EngineEventDto_Warning() when warning != null:
return warning(_that.seq,_that.message);case EngineEventDto_PlaybackFailed() when playbackFailed != null:
return playbackFailed(_that.seq,_that.trackId,_that.error);case EngineEventDto_SongSkipped() when songSkipped != null:
return songSkipped(_that.seq,_that.trackId,_that.error);case EngineEventDto_Other() when other != null:
return other(_that.seq);case EngineEventDto_Lagged() when lagged != null:
return lagged(_that.missed);case _:
  return null;

}
}

}

/// @nodoc


class EngineEventDto_TrackChanged extends EngineEventDto {
  const EngineEventDto_TrackChanged({required this.seq, this.trackId}): super._();
  

 final  BigInt seq;
 final  String? trackId;

/// Create a copy of EngineEventDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$EngineEventDto_TrackChangedCopyWith<EngineEventDto_TrackChanged> get copyWith => _$EngineEventDto_TrackChangedCopyWithImpl<EngineEventDto_TrackChanged>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is EngineEventDto_TrackChanged&&(identical(other.seq, seq) || other.seq == seq)&&(identical(other.trackId, trackId) || other.trackId == trackId));
}


@override
int get hashCode {
    return Object.hash(runtimeType,seq,trackId);
}

@override
String toString() {
    return 'EngineEventDto.trackChanged(seq: $seq, trackId: $trackId)';
}


}

/// @nodoc
abstract mixin class $EngineEventDto_TrackChangedCopyWith<$Res> implements $EngineEventDtoCopyWith<$Res> {
  factory $EngineEventDto_TrackChangedCopyWith(EngineEventDto_TrackChanged value, $Res Function(EngineEventDto_TrackChanged) _then) = _$EngineEventDto_TrackChangedCopyWithImpl;
@useResult
$Res call({
 BigInt seq, String? trackId
});




}
/// @nodoc
class _$EngineEventDto_TrackChangedCopyWithImpl<$Res>
    implements $EngineEventDto_TrackChangedCopyWith<$Res> {
  _$EngineEventDto_TrackChangedCopyWithImpl(this._self, this._then);

  final EngineEventDto_TrackChanged _self;
  final $Res Function(EngineEventDto_TrackChanged) _then;

/// Create a copy of EngineEventDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? seq = null,Object? trackId = freezed,}) {
  return _then(EngineEventDto_TrackChanged(
seq: null == seq ? _self.seq : seq // ignore: cast_nullable_to_non_nullable
as BigInt,trackId: freezed == trackId ? _self.trackId : trackId // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

/// @nodoc


class EngineEventDto_QueueUpdated extends EngineEventDto {
  const EngineEventDto_QueueUpdated({required this.seq, required this.revision}): super._();
  

 final  BigInt seq;
 final  BigInt revision;

/// Create a copy of EngineEventDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$EngineEventDto_QueueUpdatedCopyWith<EngineEventDto_QueueUpdated> get copyWith => _$EngineEventDto_QueueUpdatedCopyWithImpl<EngineEventDto_QueueUpdated>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is EngineEventDto_QueueUpdated&&(identical(other.seq, seq) || other.seq == seq)&&(identical(other.revision, revision) || other.revision == revision));
}


@override
int get hashCode {
    return Object.hash(runtimeType,seq,revision);
}

@override
String toString() {
    return 'EngineEventDto.queueUpdated(seq: $seq, revision: $revision)';
}


}

/// @nodoc
abstract mixin class $EngineEventDto_QueueUpdatedCopyWith<$Res> implements $EngineEventDtoCopyWith<$Res> {
  factory $EngineEventDto_QueueUpdatedCopyWith(EngineEventDto_QueueUpdated value, $Res Function(EngineEventDto_QueueUpdated) _then) = _$EngineEventDto_QueueUpdatedCopyWithImpl;
@useResult
$Res call({
 BigInt seq, BigInt revision
});




}
/// @nodoc
class _$EngineEventDto_QueueUpdatedCopyWithImpl<$Res>
    implements $EngineEventDto_QueueUpdatedCopyWith<$Res> {
  _$EngineEventDto_QueueUpdatedCopyWithImpl(this._self, this._then);

  final EngineEventDto_QueueUpdated _self;
  final $Res Function(EngineEventDto_QueueUpdated) _then;

/// Create a copy of EngineEventDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? seq = null,Object? revision = null,}) {
  return _then(EngineEventDto_QueueUpdated(
seq: null == seq ? _self.seq : seq // ignore: cast_nullable_to_non_nullable
as BigInt,revision: null == revision ? _self.revision : revision // ignore: cast_nullable_to_non_nullable
as BigInt,
  ));
}


}

/// @nodoc


class EngineEventDto_PlaybackStateChanged extends EngineEventDto {
  const EngineEventDto_PlaybackStateChanged({required this.seq, required this.state}): super._();
  

 final  BigInt seq;
 final  PlaybackStateDto state;

/// Create a copy of EngineEventDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$EngineEventDto_PlaybackStateChangedCopyWith<EngineEventDto_PlaybackStateChanged> get copyWith => _$EngineEventDto_PlaybackStateChangedCopyWithImpl<EngineEventDto_PlaybackStateChanged>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is EngineEventDto_PlaybackStateChanged&&(identical(other.seq, seq) || other.seq == seq)&&(identical(other.state, state) || other.state == state));
}


@override
int get hashCode {
    return Object.hash(runtimeType,seq,state);
}

@override
String toString() {
    return 'EngineEventDto.playbackStateChanged(seq: $seq, state: $state)';
}


}

/// @nodoc
abstract mixin class $EngineEventDto_PlaybackStateChangedCopyWith<$Res> implements $EngineEventDtoCopyWith<$Res> {
  factory $EngineEventDto_PlaybackStateChangedCopyWith(EngineEventDto_PlaybackStateChanged value, $Res Function(EngineEventDto_PlaybackStateChanged) _then) = _$EngineEventDto_PlaybackStateChangedCopyWithImpl;
@useResult
$Res call({
 BigInt seq, PlaybackStateDto state
});




}
/// @nodoc
class _$EngineEventDto_PlaybackStateChangedCopyWithImpl<$Res>
    implements $EngineEventDto_PlaybackStateChangedCopyWith<$Res> {
  _$EngineEventDto_PlaybackStateChangedCopyWithImpl(this._self, this._then);

  final EngineEventDto_PlaybackStateChanged _self;
  final $Res Function(EngineEventDto_PlaybackStateChanged) _then;

/// Create a copy of EngineEventDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? seq = null,Object? state = null,}) {
  return _then(EngineEventDto_PlaybackStateChanged(
seq: null == seq ? _self.seq : seq // ignore: cast_nullable_to_non_nullable
as BigInt,state: null == state ? _self.state : state // ignore: cast_nullable_to_non_nullable
as PlaybackStateDto,
  ));
}


}

/// @nodoc


class EngineEventDto_Warning extends EngineEventDto {
  const EngineEventDto_Warning({required this.seq, required this.message}): super._();
  

 final  BigInt seq;
 final  String message;

/// Create a copy of EngineEventDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$EngineEventDto_WarningCopyWith<EngineEventDto_Warning> get copyWith => _$EngineEventDto_WarningCopyWithImpl<EngineEventDto_Warning>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is EngineEventDto_Warning&&(identical(other.seq, seq) || other.seq == seq)&&(identical(other.message, message) || other.message == message));
}


@override
int get hashCode {
    return Object.hash(runtimeType,seq,message);
}

@override
String toString() {
    return 'EngineEventDto.warning(seq: $seq, message: $message)';
}


}

/// @nodoc
abstract mixin class $EngineEventDto_WarningCopyWith<$Res> implements $EngineEventDtoCopyWith<$Res> {
  factory $EngineEventDto_WarningCopyWith(EngineEventDto_Warning value, $Res Function(EngineEventDto_Warning) _then) = _$EngineEventDto_WarningCopyWithImpl;
@useResult
$Res call({
 BigInt seq, String message
});




}
/// @nodoc
class _$EngineEventDto_WarningCopyWithImpl<$Res>
    implements $EngineEventDto_WarningCopyWith<$Res> {
  _$EngineEventDto_WarningCopyWithImpl(this._self, this._then);

  final EngineEventDto_Warning _self;
  final $Res Function(EngineEventDto_Warning) _then;

/// Create a copy of EngineEventDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? seq = null,Object? message = null,}) {
  return _then(EngineEventDto_Warning(
seq: null == seq ? _self.seq : seq // ignore: cast_nullable_to_non_nullable
as BigInt,message: null == message ? _self.message : message // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class EngineEventDto_PlaybackFailed extends EngineEventDto {
  const EngineEventDto_PlaybackFailed({required this.seq, required this.trackId, required this.error}): super._();
  

 final  BigInt seq;
 final  String trackId;
 final  BridgeError error;

/// Create a copy of EngineEventDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$EngineEventDto_PlaybackFailedCopyWith<EngineEventDto_PlaybackFailed> get copyWith => _$EngineEventDto_PlaybackFailedCopyWithImpl<EngineEventDto_PlaybackFailed>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is EngineEventDto_PlaybackFailed&&(identical(other.seq, seq) || other.seq == seq)&&(identical(other.trackId, trackId) || other.trackId == trackId)&&(identical(other.error, error) || other.error == error));
}


@override
int get hashCode {
    return Object.hash(runtimeType,seq,trackId,error);
}

@override
String toString() {
    return 'EngineEventDto.playbackFailed(seq: $seq, trackId: $trackId, error: $error)';
}


}

/// @nodoc
abstract mixin class $EngineEventDto_PlaybackFailedCopyWith<$Res> implements $EngineEventDtoCopyWith<$Res> {
  factory $EngineEventDto_PlaybackFailedCopyWith(EngineEventDto_PlaybackFailed value, $Res Function(EngineEventDto_PlaybackFailed) _then) = _$EngineEventDto_PlaybackFailedCopyWithImpl;
@useResult
$Res call({
 BigInt seq, String trackId, BridgeError error
});




}
/// @nodoc
class _$EngineEventDto_PlaybackFailedCopyWithImpl<$Res>
    implements $EngineEventDto_PlaybackFailedCopyWith<$Res> {
  _$EngineEventDto_PlaybackFailedCopyWithImpl(this._self, this._then);

  final EngineEventDto_PlaybackFailed _self;
  final $Res Function(EngineEventDto_PlaybackFailed) _then;

/// Create a copy of EngineEventDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? seq = null,Object? trackId = null,Object? error = null,}) {
  return _then(EngineEventDto_PlaybackFailed(
seq: null == seq ? _self.seq : seq // ignore: cast_nullable_to_non_nullable
as BigInt,trackId: null == trackId ? _self.trackId : trackId // ignore: cast_nullable_to_non_nullable
as String,error: null == error ? _self.error : error // ignore: cast_nullable_to_non_nullable
as BridgeError,
  ));
}


}

/// @nodoc


class EngineEventDto_SongSkipped extends EngineEventDto {
  const EngineEventDto_SongSkipped({required this.seq, required this.trackId, required this.error}): super._();
  

 final  BigInt seq;
 final  String trackId;
 final  BridgeError error;

/// Create a copy of EngineEventDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$EngineEventDto_SongSkippedCopyWith<EngineEventDto_SongSkipped> get copyWith => _$EngineEventDto_SongSkippedCopyWithImpl<EngineEventDto_SongSkipped>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is EngineEventDto_SongSkipped&&(identical(other.seq, seq) || other.seq == seq)&&(identical(other.trackId, trackId) || other.trackId == trackId)&&(identical(other.error, error) || other.error == error));
}


@override
int get hashCode {
    return Object.hash(runtimeType,seq,trackId,error);
}

@override
String toString() {
    return 'EngineEventDto.songSkipped(seq: $seq, trackId: $trackId, error: $error)';
}


}

/// @nodoc
abstract mixin class $EngineEventDto_SongSkippedCopyWith<$Res> implements $EngineEventDtoCopyWith<$Res> {
  factory $EngineEventDto_SongSkippedCopyWith(EngineEventDto_SongSkipped value, $Res Function(EngineEventDto_SongSkipped) _then) = _$EngineEventDto_SongSkippedCopyWithImpl;
@useResult
$Res call({
 BigInt seq, String trackId, BridgeError error
});




}
/// @nodoc
class _$EngineEventDto_SongSkippedCopyWithImpl<$Res>
    implements $EngineEventDto_SongSkippedCopyWith<$Res> {
  _$EngineEventDto_SongSkippedCopyWithImpl(this._self, this._then);

  final EngineEventDto_SongSkipped _self;
  final $Res Function(EngineEventDto_SongSkipped) _then;

/// Create a copy of EngineEventDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? seq = null,Object? trackId = null,Object? error = null,}) {
  return _then(EngineEventDto_SongSkipped(
seq: null == seq ? _self.seq : seq // ignore: cast_nullable_to_non_nullable
as BigInt,trackId: null == trackId ? _self.trackId : trackId // ignore: cast_nullable_to_non_nullable
as String,error: null == error ? _self.error : error // ignore: cast_nullable_to_non_nullable
as BridgeError,
  ));
}


}

/// @nodoc


class EngineEventDto_Other extends EngineEventDto {
  const EngineEventDto_Other({required this.seq}): super._();
  

 final  BigInt seq;

/// Create a copy of EngineEventDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$EngineEventDto_OtherCopyWith<EngineEventDto_Other> get copyWith => _$EngineEventDto_OtherCopyWithImpl<EngineEventDto_Other>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is EngineEventDto_Other&&(identical(other.seq, seq) || other.seq == seq));
}


@override
int get hashCode {
    return Object.hash(runtimeType,seq);
}

@override
String toString() {
    return 'EngineEventDto.other(seq: $seq)';
}


}

/// @nodoc
abstract mixin class $EngineEventDto_OtherCopyWith<$Res> implements $EngineEventDtoCopyWith<$Res> {
  factory $EngineEventDto_OtherCopyWith(EngineEventDto_Other value, $Res Function(EngineEventDto_Other) _then) = _$EngineEventDto_OtherCopyWithImpl;
@useResult
$Res call({
 BigInt seq
});




}
/// @nodoc
class _$EngineEventDto_OtherCopyWithImpl<$Res>
    implements $EngineEventDto_OtherCopyWith<$Res> {
  _$EngineEventDto_OtherCopyWithImpl(this._self, this._then);

  final EngineEventDto_Other _self;
  final $Res Function(EngineEventDto_Other) _then;

/// Create a copy of EngineEventDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? seq = null,}) {
  return _then(EngineEventDto_Other(
seq: null == seq ? _self.seq : seq // ignore: cast_nullable_to_non_nullable
as BigInt,
  ));
}


}

/// @nodoc


class EngineEventDto_Lagged extends EngineEventDto {
  const EngineEventDto_Lagged({required this.missed}): super._();
  

 final  BigInt missed;

/// Create a copy of EngineEventDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$EngineEventDto_LaggedCopyWith<EngineEventDto_Lagged> get copyWith => _$EngineEventDto_LaggedCopyWithImpl<EngineEventDto_Lagged>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is EngineEventDto_Lagged&&(identical(other.missed, missed) || other.missed == missed));
}


@override
int get hashCode {
    return Object.hash(runtimeType,missed);
}

@override
String toString() {
    return 'EngineEventDto.lagged(missed: $missed)';
}


}

/// @nodoc
abstract mixin class $EngineEventDto_LaggedCopyWith<$Res> implements $EngineEventDtoCopyWith<$Res> {
  factory $EngineEventDto_LaggedCopyWith(EngineEventDto_Lagged value, $Res Function(EngineEventDto_Lagged) _then) = _$EngineEventDto_LaggedCopyWithImpl;
@useResult
$Res call({
 BigInt missed
});




}
/// @nodoc
class _$EngineEventDto_LaggedCopyWithImpl<$Res>
    implements $EngineEventDto_LaggedCopyWith<$Res> {
  _$EngineEventDto_LaggedCopyWithImpl(this._self, this._then);

  final EngineEventDto_Lagged _self;
  final $Res Function(EngineEventDto_Lagged) _then;

/// Create a copy of EngineEventDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? missed = null,}) {
  return _then(EngineEventDto_Lagged(
missed: null == missed ? _self.missed : missed // ignore: cast_nullable_to_non_nullable
as BigInt,
  ));
}


}

/// @nodoc
mixin _$PlayerCommandDto {





@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is PlayerCommandDto);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'PlayerCommandDto()';
}


}

/// @nodoc
class $PlayerCommandDtoCopyWith<$Res>  {
$PlayerCommandDtoCopyWith(PlayerCommandDto _, $Res Function(PlayerCommandDto) __);
}


/// Adds pattern-matching-related methods to [PlayerCommandDto].
extension PlayerCommandDtoPatterns on PlayerCommandDto {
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

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( PlayerCommandDto_Load value)?  load,TResult Function( PlayerCommandDto_Preload value)?  preload,TResult Function( PlayerCommandDto_ClearPreload value)?  clearPreload,TResult Function( PlayerCommandDto_Play value)?  play,TResult Function( PlayerCommandDto_Pause value)?  pause,TResult Function( PlayerCommandDto_Seek value)?  seek,TResult Function( PlayerCommandDto_Stop value)?  stop,TResult Function( PlayerCommandDto_SetVolume value)?  setVolume,TResult Function( PlayerCommandDto_SetFilters value)?  setFilters,TResult Function( PlayerCommandDto_FilterCommand value)?  filterCommand,required TResult orElse(),}){
final _that = this;
switch (_that) {
case PlayerCommandDto_Load() when load != null:
return load(_that);case PlayerCommandDto_Preload() when preload != null:
return preload(_that);case PlayerCommandDto_ClearPreload() when clearPreload != null:
return clearPreload(_that);case PlayerCommandDto_Play() when play != null:
return play(_that);case PlayerCommandDto_Pause() when pause != null:
return pause(_that);case PlayerCommandDto_Seek() when seek != null:
return seek(_that);case PlayerCommandDto_Stop() when stop != null:
return stop(_that);case PlayerCommandDto_SetVolume() when setVolume != null:
return setVolume(_that);case PlayerCommandDto_SetFilters() when setFilters != null:
return setFilters(_that);case PlayerCommandDto_FilterCommand() when filterCommand != null:
return filterCommand(_that);case _:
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

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( PlayerCommandDto_Load value)  load,required TResult Function( PlayerCommandDto_Preload value)  preload,required TResult Function( PlayerCommandDto_ClearPreload value)  clearPreload,required TResult Function( PlayerCommandDto_Play value)  play,required TResult Function( PlayerCommandDto_Pause value)  pause,required TResult Function( PlayerCommandDto_Seek value)  seek,required TResult Function( PlayerCommandDto_Stop value)  stop,required TResult Function( PlayerCommandDto_SetVolume value)  setVolume,required TResult Function( PlayerCommandDto_SetFilters value)  setFilters,required TResult Function( PlayerCommandDto_FilterCommand value)  filterCommand,}){
final _that = this;
switch (_that) {
case PlayerCommandDto_Load():
return load(_that);case PlayerCommandDto_Preload():
return preload(_that);case PlayerCommandDto_ClearPreload():
return clearPreload(_that);case PlayerCommandDto_Play():
return play(_that);case PlayerCommandDto_Pause():
return pause(_that);case PlayerCommandDto_Seek():
return seek(_that);case PlayerCommandDto_Stop():
return stop(_that);case PlayerCommandDto_SetVolume():
return setVolume(_that);case PlayerCommandDto_SetFilters():
return setFilters(_that);case PlayerCommandDto_FilterCommand():
return filterCommand(_that);}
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

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( PlayerCommandDto_Load value)?  load,TResult? Function( PlayerCommandDto_Preload value)?  preload,TResult? Function( PlayerCommandDto_ClearPreload value)?  clearPreload,TResult? Function( PlayerCommandDto_Play value)?  play,TResult? Function( PlayerCommandDto_Pause value)?  pause,TResult? Function( PlayerCommandDto_Seek value)?  seek,TResult? Function( PlayerCommandDto_Stop value)?  stop,TResult? Function( PlayerCommandDto_SetVolume value)?  setVolume,TResult? Function( PlayerCommandDto_SetFilters value)?  setFilters,TResult? Function( PlayerCommandDto_FilterCommand value)?  filterCommand,}){
final _that = this;
switch (_that) {
case PlayerCommandDto_Load() when load != null:
return load(_that);case PlayerCommandDto_Preload() when preload != null:
return preload(_that);case PlayerCommandDto_ClearPreload() when clearPreload != null:
return clearPreload(_that);case PlayerCommandDto_Play() when play != null:
return play(_that);case PlayerCommandDto_Pause() when pause != null:
return pause(_that);case PlayerCommandDto_Seek() when seek != null:
return seek(_that);case PlayerCommandDto_Stop() when stop != null:
return stop(_that);case PlayerCommandDto_SetVolume() when setVolume != null:
return setVolume(_that);case PlayerCommandDto_SetFilters() when setFilters != null:
return setFilters(_that);case PlayerCommandDto_FilterCommand() when filterCommand != null:
return filterCommand(_that);case _:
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

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( int load,  BigInt entryId,  MediaSourceDto source,  BigInt startMs,  bool autoplay)?  load,TResult Function( BigInt entryId,  MediaSourceDto source)?  preload,TResult Function()?  clearPreload,TResult Function()?  play,TResult Function()?  pause,TResult Function( BigInt positionMs)?  seek,TResult Function()?  stop,TResult Function( double volume)?  setVolume,TResult Function( String af)?  setFilters,TResult Function( String label,  String param,  String value)?  filterCommand,required TResult orElse(),}) {final _that = this;
switch (_that) {
case PlayerCommandDto_Load() when load != null:
return load(_that.load,_that.entryId,_that.source,_that.startMs,_that.autoplay);case PlayerCommandDto_Preload() when preload != null:
return preload(_that.entryId,_that.source);case PlayerCommandDto_ClearPreload() when clearPreload != null:
return clearPreload();case PlayerCommandDto_Play() when play != null:
return play();case PlayerCommandDto_Pause() when pause != null:
return pause();case PlayerCommandDto_Seek() when seek != null:
return seek(_that.positionMs);case PlayerCommandDto_Stop() when stop != null:
return stop();case PlayerCommandDto_SetVolume() when setVolume != null:
return setVolume(_that.volume);case PlayerCommandDto_SetFilters() when setFilters != null:
return setFilters(_that.af);case PlayerCommandDto_FilterCommand() when filterCommand != null:
return filterCommand(_that.label,_that.param,_that.value);case _:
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

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( int load,  BigInt entryId,  MediaSourceDto source,  BigInt startMs,  bool autoplay)  load,required TResult Function( BigInt entryId,  MediaSourceDto source)  preload,required TResult Function()  clearPreload,required TResult Function()  play,required TResult Function()  pause,required TResult Function( BigInt positionMs)  seek,required TResult Function()  stop,required TResult Function( double volume)  setVolume,required TResult Function( String af)  setFilters,required TResult Function( String label,  String param,  String value)  filterCommand,}) {final _that = this;
switch (_that) {
case PlayerCommandDto_Load():
return load(_that.load,_that.entryId,_that.source,_that.startMs,_that.autoplay);case PlayerCommandDto_Preload():
return preload(_that.entryId,_that.source);case PlayerCommandDto_ClearPreload():
return clearPreload();case PlayerCommandDto_Play():
return play();case PlayerCommandDto_Pause():
return pause();case PlayerCommandDto_Seek():
return seek(_that.positionMs);case PlayerCommandDto_Stop():
return stop();case PlayerCommandDto_SetVolume():
return setVolume(_that.volume);case PlayerCommandDto_SetFilters():
return setFilters(_that.af);case PlayerCommandDto_FilterCommand():
return filterCommand(_that.label,_that.param,_that.value);}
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

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( int load,  BigInt entryId,  MediaSourceDto source,  BigInt startMs,  bool autoplay)?  load,TResult? Function( BigInt entryId,  MediaSourceDto source)?  preload,TResult? Function()?  clearPreload,TResult? Function()?  play,TResult? Function()?  pause,TResult? Function( BigInt positionMs)?  seek,TResult? Function()?  stop,TResult? Function( double volume)?  setVolume,TResult? Function( String af)?  setFilters,TResult? Function( String label,  String param,  String value)?  filterCommand,}) {final _that = this;
switch (_that) {
case PlayerCommandDto_Load() when load != null:
return load(_that.load,_that.entryId,_that.source,_that.startMs,_that.autoplay);case PlayerCommandDto_Preload() when preload != null:
return preload(_that.entryId,_that.source);case PlayerCommandDto_ClearPreload() when clearPreload != null:
return clearPreload();case PlayerCommandDto_Play() when play != null:
return play();case PlayerCommandDto_Pause() when pause != null:
return pause();case PlayerCommandDto_Seek() when seek != null:
return seek(_that.positionMs);case PlayerCommandDto_Stop() when stop != null:
return stop();case PlayerCommandDto_SetVolume() when setVolume != null:
return setVolume(_that.volume);case PlayerCommandDto_SetFilters() when setFilters != null:
return setFilters(_that.af);case PlayerCommandDto_FilterCommand() when filterCommand != null:
return filterCommand(_that.label,_that.param,_that.value);case _:
  return null;

}
}

}

/// @nodoc


class PlayerCommandDto_Load extends PlayerCommandDto {
  const PlayerCommandDto_Load({required this.load, required this.entryId, required this.source, required this.startMs, required this.autoplay}): super._();
  

 final  int load;
 final  BigInt entryId;
 final  MediaSourceDto source;
 final  BigInt startMs;
 final  bool autoplay;

/// Create a copy of PlayerCommandDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PlayerCommandDto_LoadCopyWith<PlayerCommandDto_Load> get copyWith => _$PlayerCommandDto_LoadCopyWithImpl<PlayerCommandDto_Load>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is PlayerCommandDto_Load&&(identical(other.load, load) || other.load == load)&&(identical(other.entryId, entryId) || other.entryId == entryId)&&(identical(other.source, source) || other.source == source)&&(identical(other.startMs, startMs) || other.startMs == startMs)&&(identical(other.autoplay, autoplay) || other.autoplay == autoplay));
}


@override
int get hashCode {
    return Object.hash(runtimeType,load,entryId,source,startMs,autoplay);
}

@override
String toString() {
    return 'PlayerCommandDto.load(load: $load, entryId: $entryId, source: $source, startMs: $startMs, autoplay: $autoplay)';
}


}

/// @nodoc
abstract mixin class $PlayerCommandDto_LoadCopyWith<$Res> implements $PlayerCommandDtoCopyWith<$Res> {
  factory $PlayerCommandDto_LoadCopyWith(PlayerCommandDto_Load value, $Res Function(PlayerCommandDto_Load) _then) = _$PlayerCommandDto_LoadCopyWithImpl;
@useResult
$Res call({
 int load, BigInt entryId, MediaSourceDto source, BigInt startMs, bool autoplay
});




}
/// @nodoc
class _$PlayerCommandDto_LoadCopyWithImpl<$Res>
    implements $PlayerCommandDto_LoadCopyWith<$Res> {
  _$PlayerCommandDto_LoadCopyWithImpl(this._self, this._then);

  final PlayerCommandDto_Load _self;
  final $Res Function(PlayerCommandDto_Load) _then;

/// Create a copy of PlayerCommandDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? load = null,Object? entryId = null,Object? source = null,Object? startMs = null,Object? autoplay = null,}) {
  return _then(PlayerCommandDto_Load(
load: null == load ? _self.load : load // ignore: cast_nullable_to_non_nullable
as int,entryId: null == entryId ? _self.entryId : entryId // ignore: cast_nullable_to_non_nullable
as BigInt,source: null == source ? _self.source : source // ignore: cast_nullable_to_non_nullable
as MediaSourceDto,startMs: null == startMs ? _self.startMs : startMs // ignore: cast_nullable_to_non_nullable
as BigInt,autoplay: null == autoplay ? _self.autoplay : autoplay // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc


class PlayerCommandDto_Preload extends PlayerCommandDto {
  const PlayerCommandDto_Preload({required this.entryId, required this.source}): super._();
  

 final  BigInt entryId;
 final  MediaSourceDto source;

/// Create a copy of PlayerCommandDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PlayerCommandDto_PreloadCopyWith<PlayerCommandDto_Preload> get copyWith => _$PlayerCommandDto_PreloadCopyWithImpl<PlayerCommandDto_Preload>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is PlayerCommandDto_Preload&&(identical(other.entryId, entryId) || other.entryId == entryId)&&(identical(other.source, source) || other.source == source));
}


@override
int get hashCode {
    return Object.hash(runtimeType,entryId,source);
}

@override
String toString() {
    return 'PlayerCommandDto.preload(entryId: $entryId, source: $source)';
}


}

/// @nodoc
abstract mixin class $PlayerCommandDto_PreloadCopyWith<$Res> implements $PlayerCommandDtoCopyWith<$Res> {
  factory $PlayerCommandDto_PreloadCopyWith(PlayerCommandDto_Preload value, $Res Function(PlayerCommandDto_Preload) _then) = _$PlayerCommandDto_PreloadCopyWithImpl;
@useResult
$Res call({
 BigInt entryId, MediaSourceDto source
});




}
/// @nodoc
class _$PlayerCommandDto_PreloadCopyWithImpl<$Res>
    implements $PlayerCommandDto_PreloadCopyWith<$Res> {
  _$PlayerCommandDto_PreloadCopyWithImpl(this._self, this._then);

  final PlayerCommandDto_Preload _self;
  final $Res Function(PlayerCommandDto_Preload) _then;

/// Create a copy of PlayerCommandDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? entryId = null,Object? source = null,}) {
  return _then(PlayerCommandDto_Preload(
entryId: null == entryId ? _self.entryId : entryId // ignore: cast_nullable_to_non_nullable
as BigInt,source: null == source ? _self.source : source // ignore: cast_nullable_to_non_nullable
as MediaSourceDto,
  ));
}


}

/// @nodoc


class PlayerCommandDto_ClearPreload extends PlayerCommandDto {
  const PlayerCommandDto_ClearPreload(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is PlayerCommandDto_ClearPreload);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'PlayerCommandDto.clearPreload()';
}


}




/// @nodoc


class PlayerCommandDto_Play extends PlayerCommandDto {
  const PlayerCommandDto_Play(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is PlayerCommandDto_Play);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'PlayerCommandDto.play()';
}


}




/// @nodoc


class PlayerCommandDto_Pause extends PlayerCommandDto {
  const PlayerCommandDto_Pause(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is PlayerCommandDto_Pause);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'PlayerCommandDto.pause()';
}


}




/// @nodoc


class PlayerCommandDto_Seek extends PlayerCommandDto {
  const PlayerCommandDto_Seek({required this.positionMs}): super._();
  

 final  BigInt positionMs;

/// Create a copy of PlayerCommandDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PlayerCommandDto_SeekCopyWith<PlayerCommandDto_Seek> get copyWith => _$PlayerCommandDto_SeekCopyWithImpl<PlayerCommandDto_Seek>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is PlayerCommandDto_Seek&&(identical(other.positionMs, positionMs) || other.positionMs == positionMs));
}


@override
int get hashCode {
    return Object.hash(runtimeType,positionMs);
}

@override
String toString() {
    return 'PlayerCommandDto.seek(positionMs: $positionMs)';
}


}

/// @nodoc
abstract mixin class $PlayerCommandDto_SeekCopyWith<$Res> implements $PlayerCommandDtoCopyWith<$Res> {
  factory $PlayerCommandDto_SeekCopyWith(PlayerCommandDto_Seek value, $Res Function(PlayerCommandDto_Seek) _then) = _$PlayerCommandDto_SeekCopyWithImpl;
@useResult
$Res call({
 BigInt positionMs
});




}
/// @nodoc
class _$PlayerCommandDto_SeekCopyWithImpl<$Res>
    implements $PlayerCommandDto_SeekCopyWith<$Res> {
  _$PlayerCommandDto_SeekCopyWithImpl(this._self, this._then);

  final PlayerCommandDto_Seek _self;
  final $Res Function(PlayerCommandDto_Seek) _then;

/// Create a copy of PlayerCommandDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? positionMs = null,}) {
  return _then(PlayerCommandDto_Seek(
positionMs: null == positionMs ? _self.positionMs : positionMs // ignore: cast_nullable_to_non_nullable
as BigInt,
  ));
}


}

/// @nodoc


class PlayerCommandDto_Stop extends PlayerCommandDto {
  const PlayerCommandDto_Stop(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is PlayerCommandDto_Stop);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'PlayerCommandDto.stop()';
}


}




/// @nodoc


class PlayerCommandDto_SetVolume extends PlayerCommandDto {
  const PlayerCommandDto_SetVolume({required this.volume}): super._();
  

 final  double volume;

/// Create a copy of PlayerCommandDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PlayerCommandDto_SetVolumeCopyWith<PlayerCommandDto_SetVolume> get copyWith => _$PlayerCommandDto_SetVolumeCopyWithImpl<PlayerCommandDto_SetVolume>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is PlayerCommandDto_SetVolume&&(identical(other.volume, volume) || other.volume == volume));
}


@override
int get hashCode {
    return Object.hash(runtimeType,volume);
}

@override
String toString() {
    return 'PlayerCommandDto.setVolume(volume: $volume)';
}


}

/// @nodoc
abstract mixin class $PlayerCommandDto_SetVolumeCopyWith<$Res> implements $PlayerCommandDtoCopyWith<$Res> {
  factory $PlayerCommandDto_SetVolumeCopyWith(PlayerCommandDto_SetVolume value, $Res Function(PlayerCommandDto_SetVolume) _then) = _$PlayerCommandDto_SetVolumeCopyWithImpl;
@useResult
$Res call({
 double volume
});




}
/// @nodoc
class _$PlayerCommandDto_SetVolumeCopyWithImpl<$Res>
    implements $PlayerCommandDto_SetVolumeCopyWith<$Res> {
  _$PlayerCommandDto_SetVolumeCopyWithImpl(this._self, this._then);

  final PlayerCommandDto_SetVolume _self;
  final $Res Function(PlayerCommandDto_SetVolume) _then;

/// Create a copy of PlayerCommandDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? volume = null,}) {
  return _then(PlayerCommandDto_SetVolume(
volume: null == volume ? _self.volume : volume // ignore: cast_nullable_to_non_nullable
as double,
  ));
}


}

/// @nodoc


class PlayerCommandDto_SetFilters extends PlayerCommandDto {
  const PlayerCommandDto_SetFilters({required this.af}): super._();
  

 final  String af;

/// Create a copy of PlayerCommandDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PlayerCommandDto_SetFiltersCopyWith<PlayerCommandDto_SetFilters> get copyWith => _$PlayerCommandDto_SetFiltersCopyWithImpl<PlayerCommandDto_SetFilters>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is PlayerCommandDto_SetFilters&&(identical(other.af, af) || other.af == af));
}


@override
int get hashCode {
    return Object.hash(runtimeType,af);
}

@override
String toString() {
    return 'PlayerCommandDto.setFilters(af: $af)';
}


}

/// @nodoc
abstract mixin class $PlayerCommandDto_SetFiltersCopyWith<$Res> implements $PlayerCommandDtoCopyWith<$Res> {
  factory $PlayerCommandDto_SetFiltersCopyWith(PlayerCommandDto_SetFilters value, $Res Function(PlayerCommandDto_SetFilters) _then) = _$PlayerCommandDto_SetFiltersCopyWithImpl;
@useResult
$Res call({
 String af
});




}
/// @nodoc
class _$PlayerCommandDto_SetFiltersCopyWithImpl<$Res>
    implements $PlayerCommandDto_SetFiltersCopyWith<$Res> {
  _$PlayerCommandDto_SetFiltersCopyWithImpl(this._self, this._then);

  final PlayerCommandDto_SetFilters _self;
  final $Res Function(PlayerCommandDto_SetFilters) _then;

/// Create a copy of PlayerCommandDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? af = null,}) {
  return _then(PlayerCommandDto_SetFilters(
af: null == af ? _self.af : af // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class PlayerCommandDto_FilterCommand extends PlayerCommandDto {
  const PlayerCommandDto_FilterCommand({required this.label, required this.param, required this.value}): super._();
  

 final  String label;
 final  String param;
 final  String value;

/// Create a copy of PlayerCommandDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PlayerCommandDto_FilterCommandCopyWith<PlayerCommandDto_FilterCommand> get copyWith => _$PlayerCommandDto_FilterCommandCopyWithImpl<PlayerCommandDto_FilterCommand>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is PlayerCommandDto_FilterCommand&&(identical(other.label, label) || other.label == label)&&(identical(other.param, param) || other.param == param)&&(identical(other.value, value) || other.value == value));
}


@override
int get hashCode {
    return Object.hash(runtimeType,label,param,value);
}

@override
String toString() {
    return 'PlayerCommandDto.filterCommand(label: $label, param: $param, value: $value)';
}


}

/// @nodoc
abstract mixin class $PlayerCommandDto_FilterCommandCopyWith<$Res> implements $PlayerCommandDtoCopyWith<$Res> {
  factory $PlayerCommandDto_FilterCommandCopyWith(PlayerCommandDto_FilterCommand value, $Res Function(PlayerCommandDto_FilterCommand) _then) = _$PlayerCommandDto_FilterCommandCopyWithImpl;
@useResult
$Res call({
 String label, String param, String value
});




}
/// @nodoc
class _$PlayerCommandDto_FilterCommandCopyWithImpl<$Res>
    implements $PlayerCommandDto_FilterCommandCopyWith<$Res> {
  _$PlayerCommandDto_FilterCommandCopyWithImpl(this._self, this._then);

  final PlayerCommandDto_FilterCommand _self;
  final $Res Function(PlayerCommandDto_FilterCommand) _then;

/// Create a copy of PlayerCommandDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? label = null,Object? param = null,Object? value = null,}) {
  return _then(PlayerCommandDto_FilterCommand(
label: null == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String,param: null == param ? _self.param : param // ignore: cast_nullable_to_non_nullable
as String,value: null == value ? _self.value : value // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc
mixin _$PlayerEventDto {

 BigInt? get entryId;
/// Create a copy of PlayerEventDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PlayerEventDtoCopyWith<PlayerEventDto> get copyWith => _$PlayerEventDtoCopyWithImpl<PlayerEventDto>(this as PlayerEventDto, _$identity);



@override
bool operator ==(Object other) {
  final _this = this as PlayerEventDto;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is PlayerEventDto&&(identical(other.entryId, _this.entryId) || other.entryId == _this.entryId));
}


@override
int get hashCode {
  final _this = this as PlayerEventDto;
  return Object.hash(runtimeType,_this.entryId);
}

@override
String toString() {
  final _this = this as PlayerEventDto;
  return 'PlayerEventDto(entryId: ${_this.entryId})';
}


}

/// @nodoc
abstract mixin class $PlayerEventDtoCopyWith<$Res>  {
  factory $PlayerEventDtoCopyWith(PlayerEventDto value, $Res Function(PlayerEventDto) _then) = _$PlayerEventDtoCopyWithImpl;
@useResult
$Res call({
 BigInt entryId
});




}
/// @nodoc
class _$PlayerEventDtoCopyWithImpl<$Res>
    implements $PlayerEventDtoCopyWith<$Res> {
  _$PlayerEventDtoCopyWithImpl(this._self, this._then);

  final PlayerEventDto _self;
  final $Res Function(PlayerEventDto) _then;

/// Create a copy of PlayerEventDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? entryId = null,}) {
  return _then(_self.copyWith(
entryId: null == entryId ? _self.entryId! : entryId // ignore: cast_nullable_to_non_nullable
as BigInt,
  ));
}

}


/// Adds pattern-matching-related methods to [PlayerEventDto].
extension PlayerEventDtoPatterns on PlayerEventDto {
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

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( PlayerEventDto_State value)?  state,TResult Function( PlayerEventDto_Position value)?  position,TResult Function( PlayerEventDto_Duration value)?  duration,TResult Function( PlayerEventDto_AdvancedTo value)?  advancedTo,TResult Function( PlayerEventDto_Ended value)?  ended,TResult Function( PlayerEventDto_Error value)?  error,required TResult orElse(),}){
final _that = this;
switch (_that) {
case PlayerEventDto_State() when state != null:
return state(_that);case PlayerEventDto_Position() when position != null:
return position(_that);case PlayerEventDto_Duration() when duration != null:
return duration(_that);case PlayerEventDto_AdvancedTo() when advancedTo != null:
return advancedTo(_that);case PlayerEventDto_Ended() when ended != null:
return ended(_that);case PlayerEventDto_Error() when error != null:
return error(_that);case _:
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

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( PlayerEventDto_State value)  state,required TResult Function( PlayerEventDto_Position value)  position,required TResult Function( PlayerEventDto_Duration value)  duration,required TResult Function( PlayerEventDto_AdvancedTo value)  advancedTo,required TResult Function( PlayerEventDto_Ended value)  ended,required TResult Function( PlayerEventDto_Error value)  error,}){
final _that = this;
switch (_that) {
case PlayerEventDto_State():
return state(_that);case PlayerEventDto_Position():
return position(_that);case PlayerEventDto_Duration():
return duration(_that);case PlayerEventDto_AdvancedTo():
return advancedTo(_that);case PlayerEventDto_Ended():
return ended(_that);case PlayerEventDto_Error():
return error(_that);}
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

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( PlayerEventDto_State value)?  state,TResult? Function( PlayerEventDto_Position value)?  position,TResult? Function( PlayerEventDto_Duration value)?  duration,TResult? Function( PlayerEventDto_AdvancedTo value)?  advancedTo,TResult? Function( PlayerEventDto_Ended value)?  ended,TResult? Function( PlayerEventDto_Error value)?  error,}){
final _that = this;
switch (_that) {
case PlayerEventDto_State() when state != null:
return state(_that);case PlayerEventDto_Position() when position != null:
return position(_that);case PlayerEventDto_Duration() when duration != null:
return duration(_that);case PlayerEventDto_AdvancedTo() when advancedTo != null:
return advancedTo(_that);case PlayerEventDto_Ended() when ended != null:
return ended(_that);case PlayerEventDto_Error() when error != null:
return error(_that);case _:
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

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( BigInt? entryId,  PlaybackStateDto state)?  state,TResult Function( BigInt entryId,  BigInt positionMs,  BigInt sampledAtUnixMs)?  position,TResult Function( BigInt entryId,  BigInt durationMs)?  duration,TResult Function( BigInt entryId)?  advancedTo,TResult Function( BigInt entryId)?  ended,TResult Function( BigInt? entryId,  PlayerErrorKindDto kind,  String message)?  error,required TResult orElse(),}) {final _that = this;
switch (_that) {
case PlayerEventDto_State() when state != null:
return state(_that.entryId,_that.state);case PlayerEventDto_Position() when position != null:
return position(_that.entryId,_that.positionMs,_that.sampledAtUnixMs);case PlayerEventDto_Duration() when duration != null:
return duration(_that.entryId,_that.durationMs);case PlayerEventDto_AdvancedTo() when advancedTo != null:
return advancedTo(_that.entryId);case PlayerEventDto_Ended() when ended != null:
return ended(_that.entryId);case PlayerEventDto_Error() when error != null:
return error(_that.entryId,_that.kind,_that.message);case _:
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

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( BigInt? entryId,  PlaybackStateDto state)  state,required TResult Function( BigInt entryId,  BigInt positionMs,  BigInt sampledAtUnixMs)  position,required TResult Function( BigInt entryId,  BigInt durationMs)  duration,required TResult Function( BigInt entryId)  advancedTo,required TResult Function( BigInt entryId)  ended,required TResult Function( BigInt? entryId,  PlayerErrorKindDto kind,  String message)  error,}) {final _that = this;
switch (_that) {
case PlayerEventDto_State():
return state(_that.entryId,_that.state);case PlayerEventDto_Position():
return position(_that.entryId,_that.positionMs,_that.sampledAtUnixMs);case PlayerEventDto_Duration():
return duration(_that.entryId,_that.durationMs);case PlayerEventDto_AdvancedTo():
return advancedTo(_that.entryId);case PlayerEventDto_Ended():
return ended(_that.entryId);case PlayerEventDto_Error():
return error(_that.entryId,_that.kind,_that.message);}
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

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( BigInt? entryId,  PlaybackStateDto state)?  state,TResult? Function( BigInt entryId,  BigInt positionMs,  BigInt sampledAtUnixMs)?  position,TResult? Function( BigInt entryId,  BigInt durationMs)?  duration,TResult? Function( BigInt entryId)?  advancedTo,TResult? Function( BigInt entryId)?  ended,TResult? Function( BigInt? entryId,  PlayerErrorKindDto kind,  String message)?  error,}) {final _that = this;
switch (_that) {
case PlayerEventDto_State() when state != null:
return state(_that.entryId,_that.state);case PlayerEventDto_Position() when position != null:
return position(_that.entryId,_that.positionMs,_that.sampledAtUnixMs);case PlayerEventDto_Duration() when duration != null:
return duration(_that.entryId,_that.durationMs);case PlayerEventDto_AdvancedTo() when advancedTo != null:
return advancedTo(_that.entryId);case PlayerEventDto_Ended() when ended != null:
return ended(_that.entryId);case PlayerEventDto_Error() when error != null:
return error(_that.entryId,_that.kind,_that.message);case _:
  return null;

}
}

}

/// @nodoc


class PlayerEventDto_State extends PlayerEventDto {
  const PlayerEventDto_State({this.entryId, required this.state}): super._();
  

@override final  BigInt? entryId;
 final  PlaybackStateDto state;

/// Create a copy of PlayerEventDto
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PlayerEventDto_StateCopyWith<PlayerEventDto_State> get copyWith => _$PlayerEventDto_StateCopyWithImpl<PlayerEventDto_State>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is PlayerEventDto_State&&(identical(other.entryId, entryId) || other.entryId == entryId)&&(identical(other.state, state) || other.state == state));
}


@override
int get hashCode {
    return Object.hash(runtimeType,entryId,state);
}

@override
String toString() {
    return 'PlayerEventDto.state(entryId: $entryId, state: $state)';
}


}

/// @nodoc
abstract mixin class $PlayerEventDto_StateCopyWith<$Res> implements $PlayerEventDtoCopyWith<$Res> {
  factory $PlayerEventDto_StateCopyWith(PlayerEventDto_State value, $Res Function(PlayerEventDto_State) _then) = _$PlayerEventDto_StateCopyWithImpl;
@override @useResult
$Res call({
 BigInt? entryId, PlaybackStateDto state
});




}
/// @nodoc
class _$PlayerEventDto_StateCopyWithImpl<$Res>
    implements $PlayerEventDto_StateCopyWith<$Res> {
  _$PlayerEventDto_StateCopyWithImpl(this._self, this._then);

  final PlayerEventDto_State _self;
  final $Res Function(PlayerEventDto_State) _then;

/// Create a copy of PlayerEventDto
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? entryId = freezed,Object? state = null,}) {
  return _then(PlayerEventDto_State(
entryId: freezed == entryId ? _self.entryId : entryId // ignore: cast_nullable_to_non_nullable
as BigInt?,state: null == state ? _self.state : state // ignore: cast_nullable_to_non_nullable
as PlaybackStateDto,
  ));
}


}

/// @nodoc


class PlayerEventDto_Position extends PlayerEventDto {
  const PlayerEventDto_Position({required this.entryId, required this.positionMs, required this.sampledAtUnixMs}): super._();
  

@override final  BigInt entryId;
 final  BigInt positionMs;
 final  BigInt sampledAtUnixMs;

/// Create a copy of PlayerEventDto
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PlayerEventDto_PositionCopyWith<PlayerEventDto_Position> get copyWith => _$PlayerEventDto_PositionCopyWithImpl<PlayerEventDto_Position>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is PlayerEventDto_Position&&(identical(other.entryId, entryId) || other.entryId == entryId)&&(identical(other.positionMs, positionMs) || other.positionMs == positionMs)&&(identical(other.sampledAtUnixMs, sampledAtUnixMs) || other.sampledAtUnixMs == sampledAtUnixMs));
}


@override
int get hashCode {
    return Object.hash(runtimeType,entryId,positionMs,sampledAtUnixMs);
}

@override
String toString() {
    return 'PlayerEventDto.position(entryId: $entryId, positionMs: $positionMs, sampledAtUnixMs: $sampledAtUnixMs)';
}


}

/// @nodoc
abstract mixin class $PlayerEventDto_PositionCopyWith<$Res> implements $PlayerEventDtoCopyWith<$Res> {
  factory $PlayerEventDto_PositionCopyWith(PlayerEventDto_Position value, $Res Function(PlayerEventDto_Position) _then) = _$PlayerEventDto_PositionCopyWithImpl;
@override @useResult
$Res call({
 BigInt entryId, BigInt positionMs, BigInt sampledAtUnixMs
});




}
/// @nodoc
class _$PlayerEventDto_PositionCopyWithImpl<$Res>
    implements $PlayerEventDto_PositionCopyWith<$Res> {
  _$PlayerEventDto_PositionCopyWithImpl(this._self, this._then);

  final PlayerEventDto_Position _self;
  final $Res Function(PlayerEventDto_Position) _then;

/// Create a copy of PlayerEventDto
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? entryId = null,Object? positionMs = null,Object? sampledAtUnixMs = null,}) {
  return _then(PlayerEventDto_Position(
entryId: null == entryId ? _self.entryId : entryId // ignore: cast_nullable_to_non_nullable
as BigInt,positionMs: null == positionMs ? _self.positionMs : positionMs // ignore: cast_nullable_to_non_nullable
as BigInt,sampledAtUnixMs: null == sampledAtUnixMs ? _self.sampledAtUnixMs : sampledAtUnixMs // ignore: cast_nullable_to_non_nullable
as BigInt,
  ));
}


}

/// @nodoc


class PlayerEventDto_Duration extends PlayerEventDto {
  const PlayerEventDto_Duration({required this.entryId, required this.durationMs}): super._();
  

@override final  BigInt entryId;
 final  BigInt durationMs;

/// Create a copy of PlayerEventDto
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PlayerEventDto_DurationCopyWith<PlayerEventDto_Duration> get copyWith => _$PlayerEventDto_DurationCopyWithImpl<PlayerEventDto_Duration>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is PlayerEventDto_Duration&&(identical(other.entryId, entryId) || other.entryId == entryId)&&(identical(other.durationMs, durationMs) || other.durationMs == durationMs));
}


@override
int get hashCode {
    return Object.hash(runtimeType,entryId,durationMs);
}

@override
String toString() {
    return 'PlayerEventDto.duration(entryId: $entryId, durationMs: $durationMs)';
}


}

/// @nodoc
abstract mixin class $PlayerEventDto_DurationCopyWith<$Res> implements $PlayerEventDtoCopyWith<$Res> {
  factory $PlayerEventDto_DurationCopyWith(PlayerEventDto_Duration value, $Res Function(PlayerEventDto_Duration) _then) = _$PlayerEventDto_DurationCopyWithImpl;
@override @useResult
$Res call({
 BigInt entryId, BigInt durationMs
});




}
/// @nodoc
class _$PlayerEventDto_DurationCopyWithImpl<$Res>
    implements $PlayerEventDto_DurationCopyWith<$Res> {
  _$PlayerEventDto_DurationCopyWithImpl(this._self, this._then);

  final PlayerEventDto_Duration _self;
  final $Res Function(PlayerEventDto_Duration) _then;

/// Create a copy of PlayerEventDto
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? entryId = null,Object? durationMs = null,}) {
  return _then(PlayerEventDto_Duration(
entryId: null == entryId ? _self.entryId : entryId // ignore: cast_nullable_to_non_nullable
as BigInt,durationMs: null == durationMs ? _self.durationMs : durationMs // ignore: cast_nullable_to_non_nullable
as BigInt,
  ));
}


}

/// @nodoc


class PlayerEventDto_AdvancedTo extends PlayerEventDto {
  const PlayerEventDto_AdvancedTo({required this.entryId}): super._();
  

@override final  BigInt entryId;

/// Create a copy of PlayerEventDto
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PlayerEventDto_AdvancedToCopyWith<PlayerEventDto_AdvancedTo> get copyWith => _$PlayerEventDto_AdvancedToCopyWithImpl<PlayerEventDto_AdvancedTo>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is PlayerEventDto_AdvancedTo&&(identical(other.entryId, entryId) || other.entryId == entryId));
}


@override
int get hashCode {
    return Object.hash(runtimeType,entryId);
}

@override
String toString() {
    return 'PlayerEventDto.advancedTo(entryId: $entryId)';
}


}

/// @nodoc
abstract mixin class $PlayerEventDto_AdvancedToCopyWith<$Res> implements $PlayerEventDtoCopyWith<$Res> {
  factory $PlayerEventDto_AdvancedToCopyWith(PlayerEventDto_AdvancedTo value, $Res Function(PlayerEventDto_AdvancedTo) _then) = _$PlayerEventDto_AdvancedToCopyWithImpl;
@override @useResult
$Res call({
 BigInt entryId
});




}
/// @nodoc
class _$PlayerEventDto_AdvancedToCopyWithImpl<$Res>
    implements $PlayerEventDto_AdvancedToCopyWith<$Res> {
  _$PlayerEventDto_AdvancedToCopyWithImpl(this._self, this._then);

  final PlayerEventDto_AdvancedTo _self;
  final $Res Function(PlayerEventDto_AdvancedTo) _then;

/// Create a copy of PlayerEventDto
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? entryId = null,}) {
  return _then(PlayerEventDto_AdvancedTo(
entryId: null == entryId ? _self.entryId : entryId // ignore: cast_nullable_to_non_nullable
as BigInt,
  ));
}


}

/// @nodoc


class PlayerEventDto_Ended extends PlayerEventDto {
  const PlayerEventDto_Ended({required this.entryId}): super._();
  

@override final  BigInt entryId;

/// Create a copy of PlayerEventDto
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PlayerEventDto_EndedCopyWith<PlayerEventDto_Ended> get copyWith => _$PlayerEventDto_EndedCopyWithImpl<PlayerEventDto_Ended>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is PlayerEventDto_Ended&&(identical(other.entryId, entryId) || other.entryId == entryId));
}


@override
int get hashCode {
    return Object.hash(runtimeType,entryId);
}

@override
String toString() {
    return 'PlayerEventDto.ended(entryId: $entryId)';
}


}

/// @nodoc
abstract mixin class $PlayerEventDto_EndedCopyWith<$Res> implements $PlayerEventDtoCopyWith<$Res> {
  factory $PlayerEventDto_EndedCopyWith(PlayerEventDto_Ended value, $Res Function(PlayerEventDto_Ended) _then) = _$PlayerEventDto_EndedCopyWithImpl;
@override @useResult
$Res call({
 BigInt entryId
});




}
/// @nodoc
class _$PlayerEventDto_EndedCopyWithImpl<$Res>
    implements $PlayerEventDto_EndedCopyWith<$Res> {
  _$PlayerEventDto_EndedCopyWithImpl(this._self, this._then);

  final PlayerEventDto_Ended _self;
  final $Res Function(PlayerEventDto_Ended) _then;

/// Create a copy of PlayerEventDto
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? entryId = null,}) {
  return _then(PlayerEventDto_Ended(
entryId: null == entryId ? _self.entryId : entryId // ignore: cast_nullable_to_non_nullable
as BigInt,
  ));
}


}

/// @nodoc


class PlayerEventDto_Error extends PlayerEventDto {
  const PlayerEventDto_Error({this.entryId, required this.kind, required this.message}): super._();
  

@override final  BigInt? entryId;
 final  PlayerErrorKindDto kind;
 final  String message;

/// Create a copy of PlayerEventDto
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PlayerEventDto_ErrorCopyWith<PlayerEventDto_Error> get copyWith => _$PlayerEventDto_ErrorCopyWithImpl<PlayerEventDto_Error>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is PlayerEventDto_Error&&(identical(other.entryId, entryId) || other.entryId == entryId)&&(identical(other.kind, kind) || other.kind == kind)&&(identical(other.message, message) || other.message == message));
}


@override
int get hashCode {
    return Object.hash(runtimeType,entryId,kind,message);
}

@override
String toString() {
    return 'PlayerEventDto.error(entryId: $entryId, kind: $kind, message: $message)';
}


}

/// @nodoc
abstract mixin class $PlayerEventDto_ErrorCopyWith<$Res> implements $PlayerEventDtoCopyWith<$Res> {
  factory $PlayerEventDto_ErrorCopyWith(PlayerEventDto_Error value, $Res Function(PlayerEventDto_Error) _then) = _$PlayerEventDto_ErrorCopyWithImpl;
@override @useResult
$Res call({
 BigInt? entryId, PlayerErrorKindDto kind, String message
});




}
/// @nodoc
class _$PlayerEventDto_ErrorCopyWithImpl<$Res>
    implements $PlayerEventDto_ErrorCopyWith<$Res> {
  _$PlayerEventDto_ErrorCopyWithImpl(this._self, this._then);

  final PlayerEventDto_Error _self;
  final $Res Function(PlayerEventDto_Error) _then;

/// Create a copy of PlayerEventDto
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? entryId = freezed,Object? kind = null,Object? message = null,}) {
  return _then(PlayerEventDto_Error(
entryId: freezed == entryId ? _self.entryId : entryId // ignore: cast_nullable_to_non_nullable
as BigInt?,kind: null == kind ? _self.kind : kind // ignore: cast_nullable_to_non_nullable
as PlayerErrorKindDto,message: null == message ? _self.message : message // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

// dart format on
